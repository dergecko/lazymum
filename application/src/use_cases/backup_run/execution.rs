//! Executing the planned actions with progress, stop and a full destination in mind.

use domain::absolute_path::AbsolutePath;
use domain::run::execution_record::{FailedFile, FileProblem};
use domain::run::progress::ProgressTracker;
use domain::snapshot::change_plan::{FileAction, PlannedFile, bytes_to_copy};
use domain::snapshot::file_metadata::FileKind;
use domain::snapshot::space_requirement::InsufficientSpace;
use jiff::Timestamp;
use tokio::sync::mpsc::unbounded_channel;

use super::preparation::PreparedSnapshot;
use super::{BackupRun, RunProgress, Target};
use crate::ports::Ports;
use crate::ports::clock::Clock;
use crate::ports::file_system::{FileSystem, FileSystemError, FileSystemErrorKind};

/// How executing the remaining actions ended.
pub(super) enum ExecutionEnd {
    /// Every action ran. Single files may have failed.
    Completed,
    /// The user stopped the run. The unfinished snapshot stays for the next run.
    Stopped,
    /// The destination filled up although the space check passed, e.g. because files grew.
    DestinationFull(InsufficientSpace),
}

/// State of a snapshot being written.
pub(super) struct Execution<'run> {
    target: &'run Target<'run>,
    prepared: &'run PreparedSnapshot,
    tracker: ProgressTracker,
    files_completed: u64,
    /// Bytes an earlier attempt already copied into the unfinished snapshot.
    bytes_already_done: u64,
    /// Bytes copied by this attempt.
    bytes_copied: u64,
    failed_files: Vec<FailedFile>,
}

impl<'run> Execution<'run> {
    /// Starts executing a prepared snapshot, continuing the progress of an earlier attempt.
    pub(super) fn new(
        target: &'run Target<'run>,
        prepared: &'run PreparedSnapshot,
        started_at: Timestamp,
    ) -> Self {
        let files_already_done = prepared.resumption.files_already_done();
        let bytes_already_done = prepared.resumption.bytes_already_done();
        Self {
            target,
            prepared,
            tracker: ProgressTracker::resuming(
                prepared.change_plan.planned_files.len() as u64,
                bytes_to_copy(&prepared.change_plan.planned_files),
                files_already_done,
                bytes_already_done,
                started_at,
            ),
            files_completed: files_already_done,
            bytes_already_done,
            bytes_copied: 0,
            failed_files: prepared.failed_files.clone(),
        }
    }

    /// Bytes copied by this attempt.
    pub(super) fn bytes_copied(&self) -> u64 {
        self.bytes_copied
    }

    /// The files that could not be backed up.
    pub(super) fn into_failed_files(self) -> Vec<FailedFile> {
        self.failed_files
    }

    fn report_progress(&mut self, now: Timestamp) {
        let progress = self.tracker.record(
            self.files_completed,
            self.bytes_already_done + self.bytes_copied,
            now,
        );
        // A dropped receiver only means nobody watches the progress.
        let _ = self.target.progress.send(RunProgress {
            plan_id: self.target.plan.id(),
            destination: self.target.destination.clone(),
            progress,
        });
    }
}

impl<P: Ports> BackupRun<P> {
    /// Runs the remaining actions. Problems with single files are collected, not fatal.
    pub(super) async fn execute_all(
        &self,
        execution: &mut Execution<'_>,
        prepared: &PreparedSnapshot,
    ) -> ExecutionEnd {
        let stop = execution.target.stop;
        for planned in &prepared.resumption.remaining_actions {
            if stop.is_cancelled() {
                return ExecutionEnd::Stopped;
            }
            let result = self.execute(execution, planned).await;
            if stop.is_cancelled() {
                return ExecutionEnd::Stopped;
            }
            if let Err(error) = result {
                if error.kind == FileSystemErrorKind::NoSpaceLeft {
                    return ExecutionEnd::DestinationFull(self.insufficient_space(execution).await);
                }
                execution.failed_files.push(FailedFile {
                    relative_path: planned.file.relative_path.clone(),
                    problem: error.kind.into(),
                });
            }
            execution.files_completed += 1;
            execution.report_progress(self.ports.clock().now().timestamp());
        }
        ExecutionEnd::Completed
    }

    async fn execute(
        &self,
        execution: &mut Execution<'_>,
        planned: &PlannedFile,
    ) -> Result<(), FileSystemError> {
        let target_path = execution
            .prepared
            .unfinished_folder
            .join(&planned.file.relative_path);
        match planned.action {
            FileAction::Copy => {
                let source_path = execution
                    .prepared
                    .source_paths
                    .get(&planned.file.relative_path)
                    .cloned()
                    .unwrap_or_else(|| target_path.clone());
                self.copy_with_progress(execution, &source_path, &target_path)
                    .await
            }
            FileAction::HardLinkFromPreviousSnapshot => {
                let Some(previous_snapshot_folder) = &execution.prepared.previous_snapshot_folder
                else {
                    return Err(FileSystemError {
                        path: target_path.as_path().to_path_buf(),
                        kind: FileSystemErrorKind::NotFound,
                    });
                };
                let existing_file = previous_snapshot_folder.join(&planned.file.relative_path);
                self.ports
                    .file_system()
                    .hard_link(&existing_file, &target_path)
                    .await
            }
            FileAction::CreateSymbolicLink => match &planned.file.kind {
                FileKind::SymbolicLink {
                    target_path: link_target,
                } => {
                    self.ports
                        .file_system()
                        .create_symbolic_link(link_target, &target_path)
                        .await
                }
                FileKind::RegularFile => Ok(()),
            },
            FileAction::CannotStore(reason) => {
                execution.failed_files.push(FailedFile {
                    relative_path: planned.file.relative_path.clone(),
                    problem: FileProblem::CannotStore(reason),
                });
                Ok(())
            }
        }
    }

    /// Copies a file while forwarding its byte counts as progress.
    async fn copy_with_progress(
        &self,
        execution: &mut Execution<'_>,
        source_path: &AbsolutePath,
        target_path: &AbsolutePath,
    ) -> Result<(), FileSystemError> {
        let stop = execution.target.stop;
        let (bytes_sender, mut bytes_receiver) = unbounded_channel();
        let copy = self
            .ports
            .file_system()
            .copy_file(source_path, target_path, bytes_sender);
        let forward_progress = async {
            while let Some(bytes) = bytes_receiver.recv().await {
                execution.bytes_copied += bytes;
                execution.report_progress(self.ports.clock().now().timestamp());
            }
        };
        tokio::select! {
            // A copy that is already complete counts, so the snapshot and the statistics agree.
            biased;
            (result, ()) = async { tokio::join!(copy, forward_progress) } => result,
            // The temporary file of the cut-off copy is removed when the run resumes.
            () = stop.cancelled() => Ok(()),
        }
    }

    async fn insufficient_space(&self, execution: &Execution<'_>) -> InsufficientSpace {
        let available_bytes = self
            .ports
            .file_system()
            .free_space_in_bytes(&execution.prepared.unfinished_folder)
            .await
            .unwrap_or(0);
        InsufficientSpace {
            required_bytes: execution.prepared.space_requirement.required_bytes(),
            available_bytes,
        }
    }
}
