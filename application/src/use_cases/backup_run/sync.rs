//! Bringing the newest backup another computer made onto this computer's folders.

use std::num::NonZeroU32;

use domain::absolute_path::AbsolutePath;
use domain::computer::Computer;
use domain::configuration::backup_plan::BackupPlan;
use domain::configuration::destinations::Destination;
use domain::configuration::sources::Source;
use domain::ids::{BackupPlanId, ComputerId, ExecutionRecordId};
use domain::relative_path::RelativePath;
use domain::run::execution_record::{
    ExecutionRecord, FailedFile, RunOutcome, RunStatistics, RunTrigger,
};
use domain::snapshot::change_plan::ChangeCounts;
use domain::snapshot::file_metadata::{FileKind, Manifest};
use domain::snapshot::restore::{changed_on_both, plan_restore};
use domain::snapshot::snapshot_id::SnapshotId;
use domain::snapshot::snapshot_info::SnapshotInfo;
use domain::snapshot::sync_decision::{KnownSnapshot, is_waiting, sync_base};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio_util::sync::CancellationToken;

use super::{BackupRun, BackupRunError, RunEvent, RunScope};
use crate::ports::Ports;
use crate::ports::backup_metadata::BackupMetadata;
use crate::ports::clock::Clock;
use crate::ports::file_system::{FileSystem, FileSystemError, FileSystemErrorKind};
use crate::ports::history_repository::{HistoryRepository, Page};
use crate::ports::id_generator::IdGenerator;
use crate::ports::repository::{Repository, RepositoryError};
use crate::use_cases::this_computer::ThisComputer;

/// History records looked at per page while searching for the last sync.
const HISTORY_PAGE_SIZE: NonZeroU32 = NonZeroU32::new(50).expect("50 is not zero");

/// How a sync ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncOutcome {
    /// No other computer made a backup newer than what this computer has.
    UpToDate,
    /// The records of the runs the sync made: backups of local changes and the sync itself.
    Synced(Vec<ExecutionRecord>),
}

/// Another computer's backup this computer hasn't synced yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingSync {
    /// The computer that made it.
    pub computer: Computer,
    /// The snapshot, which tells when it was taken.
    pub snapshot: SnapshotId,
}

/// What the base and the other computer's snapshot hold for one source.
struct SourceManifests {
    base: Manifest,
    snapshot: Manifest,
}

/// The other computer's snapshot a sync brings here.
struct SnapshotToSync {
    destination: Destination,
    id: SnapshotId,
    folder: AbsolutePath,
    info: SnapshotInfo,
    /// This computer's last backup or sync on that place, the state both computers started from.
    base: Option<AbsolutePath>,
}

impl<P: Ports> BackupRun<P> {
    /// Brings the newest snapshot another computer made onto the plan's folders, deletions included.
    ///
    /// Changes made here since this computer's last backup or sync are backed up first, so they stay
    /// as a version. Then a backup follows the sync, so the newest snapshot is the synced state again.
    pub async fn sync(
        &self,
        plan_id: BackupPlanId,
        events: UnboundedSender<RunEvent>,
        stop: CancellationToken,
    ) -> Result<SyncOutcome, BackupRunError> {
        let plan = self.load_plan(plan_id).await?;
        let computer = ThisComputer::new(self.ports.clone()).identify().await?;
        let last_synced = self.last_synced_snapshot(plan_id).await?;
        let Some(to_sync) = self.snapshot_to_sync(&plan, computer.id, last_synced).await else {
            return Ok(SyncOutcome::UpToDate);
        };

        let mut records = Vec::new();
        // Found before backing up, because the backup becomes this computer's newest snapshot.
        let base = match &to_sync.base {
            Some(base) => self.recorded_manifest_of(base).await,
            // Without a base nothing was there.
            None => Manifest::default(),
        };
        let has_local_changes = self.has_local_changes(&plan, &base).await;
        if has_local_changes {
            records.extend(self.back_up(plan_id, &events, &stop).await?);
        }
        if stop.is_cancelled() {
            return Ok(SyncOutcome::Synced(records));
        }
        records.push(self.mirror(&plan, &to_sync, &base, &events).await?);
        if has_local_changes {
            records.extend(self.back_up(plan_id, &events, &stop).await?);
        }
        Ok(SyncOutcome::Synced(records))
    }

    /// Another computer's backup newer than this computer's newest one and its last sync, if there is one.
    pub async fn waiting_sync(
        &self,
        plan_id: BackupPlanId,
    ) -> Result<Option<WaitingSync>, BackupRunError> {
        let plan = self.load_plan(plan_id).await?;
        let computer = ThisComputer::new(self.ports.clone()).identify().await?;
        let last_synced = self.last_synced_snapshot(plan_id).await?;
        Ok(self
            .snapshot_to_sync(&plan, computer.id, last_synced)
            .await
            .map(|to_sync| WaitingSync {
                computer: to_sync.info.computer,
                snapshot: to_sync.id,
            }))
    }

    /// Whether another computer made a backup newer than this computer's newest one and its last sync.
    pub(super) async fn is_sync_waiting(
        &self,
        plan: &BackupPlan,
        computer: ComputerId,
    ) -> Result<bool, RepositoryError> {
        let last_synced = self.last_synced_snapshot(plan.id()).await?;
        Ok(self
            .snapshot_to_sync(plan, computer, last_synced)
            .await
            .is_some())
    }

    async fn back_up(
        &self,
        plan_id: BackupPlanId,
        events: &UnboundedSender<RunEvent>,
        stop: &CancellationToken,
    ) -> Result<Vec<ExecutionRecord>, BackupRunError> {
        self.run(
            plan_id,
            RunTrigger::Manual,
            RunScope::AllDestinations,
            events.clone(),
            stop.clone(),
        )
        .await
    }

    /// The snapshot the plan's last successful sync brought here.
    async fn last_synced_snapshot(
        &self,
        plan_id: BackupPlanId,
    ) -> Result<Option<SnapshotId>, RepositoryError> {
        for number in 0.. {
            let page = Page {
                number,
                size: HISTORY_PAGE_SIZE,
            };
            let records = self.ports.history().list_for_plan(plan_id, page).await?;
            if records.is_empty() {
                return Ok(None);
            }
            let synced = records.iter().find_map(|record| {
                record
                    .outcome()
                    .is_some_and(RunOutcome::completes_snapshot)
                    .then(|| record.synced_snapshot())
                    .flatten()
            });
            if synced.is_some() {
                return Ok(synced);
            }
        }
        Ok(None)
    }

    /// The newest snapshot another computer made after this computer's newest one and its last sync.
    async fn snapshot_to_sync(
        &self,
        plan: &BackupPlan,
        computer: ComputerId,
        last_synced: Option<SnapshotId>,
    ) -> Option<SnapshotToSync> {
        let mut newest: Option<SnapshotToSync> = None;
        for destination in plan.destinations().list() {
            let Some(plan_folder) = self.plan_folder_on(plan.id(), destination).await else {
                continue;
            };
            let Some(mut found) = self
                .newest_readable_snapshot(&plan_folder, destination)
                .await
            else {
                continue;
            };
            let known = KnownSnapshot {
                id: found.id,
                computer: Some(found.info.computer.id),
            };
            if !is_waiting(&known, computer, last_synced)
                || newest.as_ref().is_some_and(|newest| found.id <= newest.id)
            {
                continue;
            }
            found.base = self.local_base(&plan_folder, computer, last_synced).await;
            if self
                .holds_other_files(&found.folder, found.base.as_ref())
                .await
            {
                newest = Some(found);
            }
        }
        newest
    }

    /// Whether a snapshot holds other files than `base`. Without a base it does.
    async fn holds_other_files(
        &self,
        snapshot: &AbsolutePath,
        base: Option<&AbsolutePath>,
    ) -> bool {
        let Some(base) = base else {
            return true;
        };
        // Finished snapshots never change, so two of them are compared once.
        let pair = (snapshot.clone(), base.clone());
        if let Some(differs) = self.found().differing_contents.get(&pair) {
            return *differs;
        }
        let snapshot_files = self.recorded_manifest_of(snapshot).await;
        let differs = snapshot_files.differs_from(&self.recorded_manifest_of(base).await);
        self.found().differing_contents.insert(pair, differs);
        differs
    }

    /// The newest snapshot on the destination whose info can be read.
    async fn newest_readable_snapshot(
        &self,
        plan_folder: &AbsolutePath,
        destination: &Destination,
    ) -> Option<SnapshotToSync> {
        for snapshot in self.finished_snapshots_in(plan_folder).await.iter().rev() {
            let folder = plan_folder.join(&snapshot.finished_name());
            if let Some(info) = self.info_of(&folder).await {
                return Some(SnapshotToSync {
                    destination: destination.clone(),
                    id: snapshot.id(),
                    folder,
                    info,
                    base: None,
                });
            }
        }
        None
    }

    /// This computer's last backup or sync on the snapshot's place, the state both computers started from.
    async fn local_base(
        &self,
        plan_folder: &AbsolutePath,
        computer: ComputerId,
        last_synced: Option<SnapshotId>,
    ) -> Option<AbsolutePath> {
        let finished = self.finished_snapshots_in(plan_folder).await;
        let mut known = Vec::new();
        for snapshot in &finished {
            let info = self
                .info_of(&plan_folder.join(&snapshot.finished_name()))
                .await;
            known.push(KnownSnapshot {
                id: snapshot.id(),
                computer: info.map(|info| info.computer.id),
            });
        }
        let base = sync_base(&known, computer, last_synced)?;
        finished
            .iter()
            .find(|snapshot| snapshot.id() == base)
            .map(|snapshot| plan_folder.join(&snapshot.finished_name()))
    }

    /// Whether the folders changed since `base`.
    async fn has_local_changes(&self, plan: &BackupPlan, base: &Manifest) -> bool {
        for source in plan.sources().list() {
            let Ok(local) = self.local_manifest(&source.folder).await else {
                return true;
            };
            if local.differs_from(&base.below(&source.name.as_folder())) {
                return true;
            }
        }
        false
    }

    /// Makes each source folder hold what the snapshot holds for it and records the sync.
    async fn mirror(
        &self,
        plan: &BackupPlan,
        to_sync: &SnapshotToSync,
        base: &Manifest,
        events: &UnboundedSender<RunEvent>,
    ) -> Result<ExecutionRecord, RepositoryError> {
        let mut record = ExecutionRecord::start_sync(
            ExecutionRecordId::from_uuid(self.ports.id_generator().new_uuid()),
            plan.id(),
            to_sync.destination.clone(),
            self.ports.clock().now().timestamp(),
            to_sync.id,
        );
        self.ports.history().save(&record).await?;
        // A dropped receiver only means nobody watches the sync.
        let _ = events.send(RunEvent::DestinationStarted {
            plan_id: plan.id(),
            destination: to_sync.destination.clone(),
            is_resumed: false,
        });

        let snapshot = self.recorded_manifest_of(&to_sync.folder).await;
        let mut statistics = RunStatistics::default();
        let mut failed_files = Vec::new();
        let mut replaced_local_files = Vec::new();
        for source in plan.sources().list() {
            // A source the other computer doesn't back up stays as it is, instead of being emptied.
            if !to_sync.info.source_names.contains(&source.name) {
                continue;
            }
            let manifests = SourceManifests {
                base: base.below(&source.name.as_folder()),
                snapshot: snapshot.below(&source.name.as_folder()),
            };
            let replaced = self
                .mirror_source(
                    source,
                    to_sync,
                    &manifests,
                    &mut statistics,
                    &mut failed_files,
                )
                .await;
            replaced_local_files.extend(replaced);
        }

        let finished_at = self
            .ports
            .clock()
            .now()
            .timestamp()
            .max(record.started_at());
        // A freshly started record can always be finished once.
        let _ = record.finish_sync(
            RunOutcome::from_failed_files(failed_files),
            statistics,
            replaced_local_files,
            finished_at,
        );
        self.ports.history().save(&record).await?;
        let _ = events.send(RunEvent::DestinationFinished(record.clone()));
        Ok(record)
    }

    /// Makes the source folder hold what the snapshot holds and returns the files that changed on both computers.
    async fn mirror_source(
        &self,
        source: &Source,
        to_sync: &SnapshotToSync,
        manifests: &SourceManifests,
        statistics: &mut RunStatistics,
        failed_files: &mut Vec<FailedFile>,
    ) -> Vec<RelativePath> {
        let in_snapshot = to_sync.folder.join(&source.name.as_folder());
        let failed = |relative_path: &RelativePath, problem| FailedFile {
            relative_path: source.name.as_folder().join(relative_path),
            problem,
        };
        let local = match self.local_manifest(&source.folder).await {
            Ok(local) => local,
            Err(error) => {
                failed_files.push(FailedFile {
                    relative_path: source.name.as_folder(),
                    problem: error.kind.into(),
                });
                return Vec::new();
            }
        };
        let snapshot = &manifests.snapshot;
        let replaced_local_files = changed_on_both(&manifests.base, &local, snapshot)
            .iter()
            .map(|path| source.name.as_folder().join(path))
            .collect();
        let restore = plan_restore(snapshot, &local);
        add_counts(&mut statistics.change_counts, restore.change_counts);
        let file_system = self.ports.file_system();
        for path in &restore.entries_to_remove {
            if let Err(error) = file_system.remove_file(&source.folder.join(path)).await {
                failed_files.push(failed(path, error.kind.into()));
            }
        }
        for file in &restore.files_to_restore {
            let target = source.folder.join(&file.relative_path);
            let result = match &file.kind {
                FileKind::RegularFile => {
                    let (progress, _receiver) = unbounded_channel();
                    let copied = file_system
                        .copy_file(&in_snapshot.join(&file.relative_path), &target, progress)
                        .await;
                    if copied.is_ok() {
                        statistics.bytes_copied += file.size_in_bytes;
                    }
                    copied.map(|_| ())
                }
                FileKind::SymbolicLink { target_path } => {
                    file_system.create_symbolic_link(target_path, &target).await
                }
            };
            if let Err(error) = result {
                failed_files.push(failed(&file.relative_path, error.kind.into()));
            }
        }
        replaced_local_files
    }

    /// The files in a source folder. A missing folder holds none.
    async fn local_manifest(&self, folder: &AbsolutePath) -> Result<Manifest, FileSystemError> {
        match self.ports.file_system().walk(folder).await {
            Ok(walked) => Ok(Manifest::new(walked.files)),
            Err(error) if error.kind == FileSystemErrorKind::NotFound => Ok(Manifest::default()),
            Err(error) => Err(error),
        }
    }

    async fn plan_folder_on(
        &self,
        plan_id: BackupPlanId,
        destination: &Destination,
    ) -> Option<AbsolutePath> {
        let root = self.reachable_root(destination).await?;
        let key = (plan_id, root);
        let known = self.found().plan_folders.get(&key).cloned();
        if let Some(known) = known
            && self.plan_named_by_marker(&known).await == Some(plan_id)
        {
            return Some(known);
        }
        let folder = self.find_plan_folder(&key.1, plan_id).await.own_folder?;
        self.found().plan_folders.insert(key, folder.clone());
        Some(folder)
    }

    /// The info of a finished snapshot.
    pub(super) async fn info_of(&self, snapshot_folder: &AbsolutePath) -> Option<SnapshotInfo> {
        let known = self.found().snapshot_infos.get(snapshot_folder).cloned();
        if known.is_some() {
            return known;
        }
        let backup_metadata = self.ports.backup_metadata();
        let info = backup_metadata
            .read_snapshot_info(snapshot_folder)
            .await
            .ok()?;
        self.found()
            .snapshot_infos
            .insert(snapshot_folder.clone(), info.clone());
        Some(info)
    }
}

fn add_counts(total: &mut ChangeCounts, counts: ChangeCounts) {
    total.files_added += counts.files_added;
    total.files_changed += counts.files_changed;
    total.files_deleted += counts.files_deleted;
    total.files_unchanged += counts.files_unchanged;
}
