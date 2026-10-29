//! Executing the planned actions with progress, stop and a full destination in mind.

use domain::absolute_path::AbsolutePath;
use domain::run::execution_record::{FailedFile, FileProblem};
use domain::run::progress::ProgressTracker;
use domain::snapshot::change_plan::{FileAction, PlannedFile, bytes_to_copy};
use domain::snapshot::content_hash::ContentHash;
use domain::snapshot::file_metadata::FileKind;
use domain::snapshot::file_metadata::Manifest;
use domain::snapshot::space_requirement::InsufficientSpace;
use jiff::{SignedDuration, Timestamp};
use tokio::sync::mpsc::unbounded_channel;

use super::preparation::{PreparedSnapshot, manifest_entry};
use super::{BackupRun, RunEvent, RunProgress, Target};
use crate::ports::Ports;
use crate::ports::backup_metadata::BackupMetadata;
use crate::ports::clock::Clock;
use crate::ports::file_system::{FileSystem, FileSystemError, FileSystemErrorKind};

/// Done files are added to the manifest in batches of this many, or after this long.
const MANIFEST_BATCH_SIZE: usize = 1000;
const MANIFEST_BATCH_INTERVAL: SignedDuration = SignedDuration::from_secs(2);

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
    /// Bytes of moved files linked instead of copied, which count as done for progress only.
    bytes_linked: u64,
    failed_files: Vec<FailedFile>,
    /// Done files not added to the manifest yet.
    manifest_entries: Manifest,
    manifest_entry_count: usize,
    manifest_added_at: Timestamp,
    /// Whether every done file reached the manifest so far. Once not, it is never finished.
    is_manifest_whole: bool,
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
            bytes_linked: 0,
            failed_files: prepared.failed_files.clone(),
            manifest_entries: Manifest::default(),
            manifest_entry_count: 0,
            manifest_added_at: started_at,
            is_manifest_whole: prepared.is_manifest_started,
        }
    }

    fn record_done(&mut self, planned: &PlannedFile, copied_hash: Option<ContentHash>) {
        if !matches!(planned.action, FileAction::CannotStore(_)) {
            let (file, known_hash) = manifest_entry(planned, &self.prepared.previous_manifest);
            self.manifest_entries
                .extend([(file, copied_hash.or(known_hash))]);
            self.manifest_entry_count += 1;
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
            self.bytes_already_done + self.bytes_copied + self.bytes_linked,
            now,
        );
        self.target.announce(RunEvent::Progress(RunProgress {
            plan_id: self.target.plan.id(),
            destination: self.target.destination.clone(),
            progress,
        }));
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
                self.add_to_manifest(execution, true).await;
                return ExecutionEnd::Stopped;
            }
            let result = self.execute(execution, planned).await;
            if stop.is_cancelled() {
                self.add_to_manifest(execution, true).await;
                return ExecutionEnd::Stopped;
            }
            match result {
                Ok(copied_hash) => execution.record_done(planned, copied_hash),
                Err(error) if error.kind == FileSystemErrorKind::NoSpaceLeft => {
                    return ExecutionEnd::DestinationFull(self.insufficient_space(execution).await);
                }
                Err(error) => execution.failed_files.push(FailedFile {
                    relative_path: planned.file.relative_path.clone(),
                    problem: error.kind.into(),
                }),
            }
            execution.files_completed += 1;
            execution.report_progress(self.ports.clock().now().timestamp());
            self.add_to_manifest(execution, false).await;
        }
        self.add_to_manifest(execution, true).await;
        ExecutionEnd::Completed
    }

    /// Adds the done files to the manifest once a batch is full, or now if `is_due`.
    async fn add_to_manifest(&self, execution: &mut Execution<'_>, is_due: bool) {
        let now = self.ports.clock().now().timestamp();
        let is_due = is_due
            || execution.manifest_entry_count >= MANIFEST_BATCH_SIZE
            || now.duration_since(execution.manifest_added_at) >= MANIFEST_BATCH_INTERVAL;
        if !is_due || execution.manifest_entry_count == 0 || !execution.is_manifest_whole {
            return;
        }
        let entries = std::mem::take(&mut execution.manifest_entries);
        execution.manifest_entry_count = 0;
        execution.manifest_added_at = now;
        execution.is_manifest_whole = self
            .ports
            .backup_metadata()
            .append_to_manifest(&execution.prepared.unfinished_folder, &entries)
            .await
            .is_ok();
    }

    /// Marks the manifest as complete, unless a file never reached it.
    pub(super) async fn finish_manifest(&self, execution: &Execution<'_>) {
        if execution.is_manifest_whole {
            // Without the closing line the manifest is never trusted, so a failure costs only a walk.
            let _ = self
                .ports
                .backup_metadata()
                .finish_manifest(&execution.prepared.unfinished_folder)
                .await;
        }
    }

    async fn execute(
        &self,
        execution: &mut Execution<'_>,
        planned: &PlannedFile,
    ) -> Result<Option<ContentHash>, FileSystemError> {
        let target_path = execution
            .prepared
            .unfinished_folder
            .join(&planned.file.relative_path);
        let source_path = execution
            .prepared
            .source_paths
            .get(&planned.file.relative_path)
            .cloned()
            .unwrap_or_else(|| target_path.clone());
        match &planned.action {
            FileAction::Copy => {
                self.copy_with_progress(execution, &source_path, &target_path)
                    .await
            }
            FileAction::HardLinkIfSameContent {
                existing_path,
                content_hash,
            } => {
                let file_system = self.ports.file_system();
                let is_same_content =
                    file_system.hash_file(&source_path).await.ok() == Some(*content_hash);
                if is_same_content
                    && let Some(previous_snapshot_folder) =
                        &execution.prepared.previous_snapshot_folder
                    && file_system
                        .hard_link(&previous_snapshot_folder.join(existing_path), &target_path)
                        .await
                        .is_ok()
                {
                    execution.bytes_linked += planned.file.size_in_bytes;
                    return Ok(Some(*content_hash));
                }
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
                    .map(|()| None)
            }
            FileAction::CreateSymbolicLink => match &planned.file.kind {
                FileKind::SymbolicLink {
                    target_path: link_target,
                } => self
                    .ports
                    .file_system()
                    .create_symbolic_link(link_target, &target_path)
                    .await
                    .map(|()| None),
                FileKind::RegularFile => Ok(None),
            },
            FileAction::CannotStore(reason) => {
                execution.failed_files.push(FailedFile {
                    relative_path: planned.file.relative_path.clone(),
                    problem: FileProblem::CannotStore(*reason),
                });
                Ok(None)
            }
        }
    }

    /// Copies a file while forwarding its byte counts as progress. `None` when the run stopped first.
    async fn copy_with_progress(
        &self,
        execution: &mut Execution<'_>,
        source_path: &AbsolutePath,
        target_path: &AbsolutePath,
    ) -> Result<Option<ContentHash>, FileSystemError> {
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
            (result, ()) = async { tokio::join!(copy, forward_progress) } => result.map(Some),
            // The temporary file of the cut-off copy is removed when the run resumes.
            () = stop.cancelled() => Ok(None),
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
