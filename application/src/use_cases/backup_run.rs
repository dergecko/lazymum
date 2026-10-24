//! Running a backup plan: one snapshot on each destination of the plan.

use std::collections::HashMap;
use std::sync::Arc;

use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_plan::BackupPlan;
use domain::configuration::destination_group::{Destination, DestinationGroup};
use domain::configuration::source_group::SourceGroup;
use domain::ids::{BackupPlanId, ExecutionRecordId};
use domain::relative_path::RelativePath;
use domain::run::execution_record::{
    ExecutionRecord, FailedFile, FailureReason, RunOutcome, RunStatistics, RunTrigger,
};
use domain::run::progress::{Progress, ProgressTracker};
use domain::snapshot::change_plan::{
    CannotStoreReason, ChangeCounts, FileAction, PlannedFile, bytes_to_copy, plan_changes,
};
use domain::snapshot::file_metadata::{FileKind, FileMetadata, Manifest};
use domain::snapshot::snapshot_id::SnapshotId;
use domain::snapshot::space_requirement::{InsufficientSpace, SpaceRequirement};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use crate::ports::clock::Clock;
use crate::ports::file_system::{FileSystem, FileSystemError, FileSystemErrorKind};
use crate::ports::history_repository::HistoryRepository;
use crate::ports::id_generator::IdGenerator;
use crate::ports::repository::{Repository, RepositoryError};

/// Folder on each destination that holds the snapshots of all plans.
const BACKUP_FOLDER_NAME: &str = "lazymum";
/// Suffix of a snapshot folder that is still being written.
const UNFINISHED_SUFFIX: &str = ".partial";

/// Progress of a run on one destination.
#[derive(Debug, Clone, PartialEq)]
pub struct RunProgress {
    /// The running plan.
    pub plan_id: BackupPlanId,
    /// The destination being written.
    pub destination: Destination,
    /// How far the snapshot on this destination is.
    pub progress: Progress,
}

/// Reasons a run could not even start.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BackupRunError {
    /// The plan or one of its groups doesn't exist.
    #[error("{0} not found")]
    NotFound(&'static str),
    /// The storage failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// Runs backup plans on top of the ports.
pub struct BackupRun<S, D, P, H, F, C, I> {
    source_groups: Arc<S>,
    destination_groups: Arc<D>,
    plans: Arc<P>,
    history: Arc<H>,
    file_system: Arc<F>,
    clock: Arc<C>,
    id_generator: Arc<I>,
}

impl<S, D, P, H, F, C, I> BackupRun<S, D, P, H, F, C, I>
where
    S: Repository<SourceGroup>,
    D: Repository<DestinationGroup>,
    P: Repository<BackupPlan>,
    H: HistoryRepository,
    F: FileSystem,
    C: Clock,
    I: IdGenerator,
{
    /// Creates the use case on top of the given ports.
    pub fn new(
        source_groups: Arc<S>,
        destination_groups: Arc<D>,
        plans: Arc<P>,
        history: Arc<H>,
        file_system: Arc<F>,
        clock: Arc<C>,
        id_generator: Arc<I>,
    ) -> Self {
        Self {
            source_groups,
            destination_groups,
            plans,
            history,
            file_system,
            clock,
            id_generator,
        }
    }

    /// Writes a snapshot to every destination of the plan and returns one history record per destination.
    pub async fn run(
        &self,
        plan_id: BackupPlanId,
        trigger: RunTrigger,
        progress: UnboundedSender<RunProgress>,
    ) -> Result<Vec<ExecutionRecord>, BackupRunError> {
        let plan = self
            .plans
            .find(plan_id)
            .await?
            .ok_or(BackupRunError::NotFound("plan"))?;
        let source_group = self
            .source_groups
            .find(plan.source_group_id())
            .await?
            .ok_or(BackupRunError::NotFound("source group"))?;
        let destination_group = self
            .destination_groups
            .find(plan.destination_group_id())
            .await?
            .ok_or(BackupRunError::NotFound("destination group"))?;

        let mut records = Vec::new();
        for destination in destination_group.destinations() {
            let target = Target {
                plan: &plan,
                destination,
                progress: &progress,
            };
            records.push(
                self.run_on_destination(&target, &source_group, trigger)
                    .await?,
            );
        }
        Ok(records)
    }

    async fn run_on_destination(
        &self,
        target: &Target<'_>,
        source_group: &SourceGroup,
        trigger: RunTrigger,
    ) -> Result<ExecutionRecord, RepositoryError> {
        let mut record = ExecutionRecord::start(
            ExecutionRecordId::from_uuid(self.id_generator.new_uuid()),
            target.plan.id(),
            target.destination.clone(),
            trigger,
            self.clock.now().timestamp(),
            None,
        );
        self.history.save(&record).await?;

        let (outcome, statistics) = self.write_snapshot(target, source_group).await;

        // A clock set back during the run must not make the record invalid.
        let finished_at = self.clock.now().timestamp().max(record.started_at());
        // A freshly started record can always be finished once.
        let _ = record.finish(outcome, statistics, finished_at);
        self.history.save(&record).await?;
        Ok(record)
    }

    /// Writes one snapshot. File system problems become the outcome instead of an error.
    async fn write_snapshot(
        &self,
        target: &Target<'_>,
        source_group: &SourceGroup,
    ) -> (RunOutcome, RunStatistics) {
        let without_changes = |reason| (RunOutcome::Failed(reason), RunStatistics::default());
        let Some(destination_root) = self.reachable_root(target.destination).await else {
            return without_changes(FailureReason::DestinationUnreachable);
        };
        let plan_folder = destination_root
            .join(&folder_name(BACKUP_FOLDER_NAME))
            .join(&folder_name(&target.plan.id().to_string()));
        let capabilities = match self
            .file_system
            .destination_capabilities(&destination_root)
            .await
        {
            Ok(capabilities) => capabilities,
            Err(error) => return without_changes(unexpected(&error)),
        };

        let completed_snapshots = self.completed_snapshots(&plan_folder).await;
        let previous_snapshot_folder = completed_snapshots
            .last()
            .map(|(_, name)| plan_folder.join(&folder_name(name)));
        let previous_manifest = match &previous_snapshot_folder {
            Some(folder) => self.manifest_of(folder).await,
            None => Manifest::default(),
        };
        let sources = self.collect_source_files(source_group).await;
        let change_plan = plan_changes(sources.files, &previous_manifest, &capabilities);
        let change_counts = change_plan.change_counts();
        let statistics = |bytes_copied| RunStatistics {
            change_counts,
            bytes_copied,
        };

        let requirement = SpaceRequirement::for_planned_files(&change_plan.planned_files);
        let free_space = match self
            .file_system
            .free_space_in_bytes(&destination_root)
            .await
        {
            Ok(free_space) => free_space,
            Err(error) => return (RunOutcome::Failed(unexpected(&error)), statistics(0)),
        };
        if let Err(insufficient) = requirement.check(free_space) {
            return (
                RunOutcome::Failed(FailureReason::InsufficientSpace(insufficient)),
                statistics(0),
            );
        }

        let started = self.clock.now();
        let snapshot_name = SnapshotId::new(started.timestamp()).folder_name(started.time_zone());
        let unfinished_folder =
            plan_folder.join(&folder_name(&format!("{snapshot_name}{UNFINISHED_SUFFIX}")));
        if let Err(error) = self
            .file_system
            .create_directory_all(&unfinished_folder)
            .await
        {
            return (RunOutcome::Failed(unexpected(&error)), statistics(0));
        }

        let mut execution = Execution {
            target,
            unfinished_folder: &unfinished_folder,
            previous_snapshot_folder: previous_snapshot_folder.as_ref(),
            source_paths: &sources.source_paths,
            tracker: ProgressTracker::new(
                change_plan.planned_files.len() as u64,
                bytes_to_copy(&change_plan.planned_files),
                started.timestamp(),
            ),
            files_completed: 0,
            bytes_copied: 0,
            failed_files: sources.failed_files,
        };
        for planned in &change_plan.planned_files {
            if let Err(error) = self.execute(&mut execution, planned).await {
                if error.kind == FileSystemErrorKind::NoSpaceLeft {
                    return self
                        .give_up_on_full_destination(&execution, &requirement, &destination_root)
                        .await;
                }
                execution.failed_files.push(FailedFile {
                    relative_path: planned.file.relative_path.clone(),
                    reason: error.kind.to_string(),
                });
            }
            execution.files_completed += 1;
            execution.report_progress(self.clock.now().timestamp());
        }

        let finished_folder = plan_folder.join(&folder_name(&snapshot_name));
        if let Err(error) = self
            .file_system
            .rename(&unfinished_folder, &finished_folder)
            .await
        {
            return (
                RunOutcome::Failed(unexpected(&error)),
                statistics(execution.bytes_copied),
            );
        }
        self.prune(
            target.plan,
            &plan_folder,
            completed_snapshots,
            (SnapshotId::new(started.timestamp()), snapshot_name),
        )
        .await;

        let bytes_copied = execution.bytes_copied;
        (
            RunOutcome::from_failed_files(execution.failed_files),
            statistics(bytes_copied),
        )
    }

    /// The folder backups are written below, if the destination is available.
    async fn reachable_root(&self, destination: &Destination) -> Option<AbsolutePath> {
        let root = match destination {
            Destination::LocalFolder { path } => path.clone(),
            // Finding mounted USB drives comes with the USB triggers.
            Destination::UsbDrive { .. } => return None,
        };
        self.file_system
            .list_directory_names(&root)
            .await
            .ok()
            .map(|_| root)
    }

    /// Finished snapshots of the plan, oldest first, with their folder names as found on disk.
    async fn completed_snapshots(&self, plan_folder: &AbsolutePath) -> Vec<(SnapshotId, String)> {
        let names = self
            .file_system
            .list_directory_names(plan_folder)
            .await
            .unwrap_or_default();
        let mut snapshots: Vec<(SnapshotId, String)> = names
            .into_iter()
            .filter_map(|name| Some((SnapshotId::from_folder_name(&name).ok()?, name)))
            .collect();
        snapshots.sort();
        snapshots
    }

    async fn manifest_of(&self, snapshot_folder: &AbsolutePath) -> Manifest {
        // An unreadable previous snapshot only costs a full copy.
        self.file_system
            .walk(snapshot_folder)
            .await
            .map(|walked| Manifest::new(walked.files))
            .unwrap_or_default()
    }

    async fn collect_source_files(&self, source_group: &SourceGroup) -> SourceFiles {
        let mut sources = SourceFiles::default();
        for source_folder in source_group.source_folders() {
            let prefix = source_folder.without_root();
            let in_snapshot = |relative_path: &RelativePath| match &prefix {
                Some(prefix) => prefix.join(relative_path),
                None => relative_path.clone(),
            };
            match self.file_system.walk(source_folder).await {
                Ok(walked) => {
                    for file in walked.files {
                        let snapshot_path = in_snapshot(&file.relative_path);
                        sources.source_paths.insert(
                            snapshot_path.clone(),
                            source_folder.join(&file.relative_path),
                        );
                        sources.files.push(FileMetadata {
                            relative_path: snapshot_path,
                            ..file
                        });
                    }
                    sources
                        .failed_files
                        .extend(
                            walked
                                .unreadable_entries
                                .into_iter()
                                .map(|entry| FailedFile {
                                    relative_path: in_snapshot(&entry.relative_path),
                                    reason: entry.reason,
                                }),
                        );
                }
                Err(error) => sources.failed_files.push(FailedFile {
                    // Only a root folder as source has no path of its own.
                    relative_path: prefix.unwrap_or_else(|| folder_name("root")),
                    reason: error.kind.to_string(),
                }),
            }
        }
        sources
    }

    async fn execute(
        &self,
        execution: &mut Execution<'_>,
        planned: &PlannedFile,
    ) -> Result<(), FileSystemError> {
        let target_path = execution
            .unfinished_folder
            .join(&planned.file.relative_path);
        match planned.action {
            FileAction::Copy => {
                let source_path = execution
                    .source_paths
                    .get(&planned.file.relative_path)
                    .cloned()
                    .unwrap_or_else(|| target_path.clone());
                self.copy_with_progress(execution, &source_path, &target_path)
                    .await
            }
            FileAction::HardLinkFromPreviousSnapshot => {
                let Some(previous_snapshot_folder) = execution.previous_snapshot_folder else {
                    return Err(FileSystemError {
                        path: target_path.as_path().to_path_buf(),
                        kind: FileSystemErrorKind::NotFound,
                    });
                };
                let existing_file = previous_snapshot_folder.join(&planned.file.relative_path);
                self.file_system
                    .hard_link(&existing_file, &target_path)
                    .await
            }
            FileAction::CreateSymbolicLink => match &planned.file.kind {
                FileKind::SymbolicLink {
                    target_path: link_target,
                } => {
                    self.file_system
                        .create_symbolic_link(link_target, &target_path)
                        .await
                }
                FileKind::RegularFile => Ok(()),
            },
            FileAction::CannotStore(reason) => {
                execution.failed_files.push(FailedFile {
                    relative_path: planned.file.relative_path.clone(),
                    reason: describe(reason),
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
        let (bytes_sender, mut bytes_receiver) = unbounded_channel();
        let copy = self
            .file_system
            .copy_file(source_path, target_path, bytes_sender);
        let forward_progress = async {
            while let Some(bytes) = bytes_receiver.recv().await {
                execution.bytes_copied += bytes;
                execution.report_progress(self.clock.now().timestamp());
            }
        };
        let (result, ()) = tokio::join!(copy, forward_progress);
        result
    }

    async fn give_up_on_full_destination(
        &self,
        execution: &Execution<'_>,
        requirement: &SpaceRequirement,
        destination_root: &AbsolutePath,
    ) -> (RunOutcome, RunStatistics) {
        // A retry would fail the same way, so the space goes back to the user.
        let _ = self
            .file_system
            .remove_directory_recursively(execution.unfinished_folder)
            .await;
        let available_bytes = self
            .file_system
            .free_space_in_bytes(destination_root)
            .await
            .unwrap_or(0);
        (
            RunOutcome::Failed(FailureReason::InsufficientSpace(InsufficientSpace {
                required_bytes: requirement.required_bytes(),
                available_bytes,
            })),
            RunStatistics {
                change_counts: ChangeCounts::default(),
                bytes_copied: execution.bytes_copied,
            },
        )
    }

    async fn prune(
        &self,
        plan: &BackupPlan,
        plan_folder: &AbsolutePath,
        completed_snapshots: Vec<(SnapshotId, String)>,
        new_snapshot: (SnapshotId, String),
    ) {
        let mut snapshots = completed_snapshots;
        snapshots.push(new_snapshot);
        let ids: Vec<SnapshotId> = snapshots.iter().map(|(id, _)| *id).collect();
        let names: HashMap<SnapshotId, String> = snapshots.into_iter().collect();
        for id in plan.retention_policy().snapshots_to_prune(&ids) {
            if let Some(name) = names.get(&id) {
                // A snapshot that can't be pruned now is pruned by a later run.
                let _ = self
                    .file_system
                    .remove_directory_recursively(&plan_folder.join(&folder_name(name)))
                    .await;
            }
        }
    }
}

/// What a run on one destination works on.
struct Target<'run> {
    plan: &'run BackupPlan,
    destination: &'run Destination,
    progress: &'run UnboundedSender<RunProgress>,
}

/// State of a snapshot being written.
struct Execution<'run> {
    target: &'run Target<'run>,
    unfinished_folder: &'run AbsolutePath,
    previous_snapshot_folder: Option<&'run AbsolutePath>,
    source_paths: &'run HashMap<RelativePath, AbsolutePath>,
    tracker: ProgressTracker,
    files_completed: u64,
    bytes_copied: u64,
    failed_files: Vec<FailedFile>,
}

impl Execution<'_> {
    fn report_progress(&mut self, now: jiff::Timestamp) {
        let progress = self
            .tracker
            .record(self.files_completed, self.bytes_copied, now);
        // A dropped receiver only means nobody watches the progress.
        let _ = self.target.progress.send(RunProgress {
            plan_id: self.target.plan.id(),
            destination: self.target.destination.clone(),
            progress,
        });
    }
}

/// Source files with their snapshot paths, and where each one is read from.
#[derive(Default)]
struct SourceFiles {
    files: Vec<FileMetadata>,
    source_paths: HashMap<RelativePath, AbsolutePath>,
    failed_files: Vec<FailedFile>,
}

/// A single folder name as a relative path.
fn folder_name(name: &str) -> RelativePath {
    RelativePath::new(name).expect("folder names used by the run are single, non-empty components")
}

fn unexpected(error: &FileSystemError) -> FailureReason {
    FailureReason::Unexpected(error.to_string())
}

fn describe(reason: CannotStoreReason) -> String {
    match reason {
        CannotStoreReason::ExceedsMaximumFileSize {
            maximum_file_size_in_bytes,
        } => format!("larger than the destination allows ({maximum_file_size_in_bytes} bytes)"),
        CannotStoreReason::SymbolicLinksNotSupported => {
            "the destination can't store symbolic links".to_string()
        }
    }
}

#[cfg(test)]
mod tests;
