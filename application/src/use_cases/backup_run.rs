//! Running a backup plan: one snapshot on each destination of the plan.

mod destination;
mod execution;
mod preparation;
mod source_scan;
mod sync;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use domain::absolute_path::AbsolutePath;
use domain::computer::Computer;
use domain::configuration::backup_plan::BackupPlan;
use domain::configuration::destinations::Destination;
use domain::configuration::sources::Sources;
use domain::ids::{BackupPlaceId, BackupPlanId, ExecutionRecordId};
use domain::run::execution_record::{
    ExecutionRecord, FailureReason, RunOutcome, RunStatistics, RunTrigger, SkipReason,
};
use domain::run::progress::Progress;
use domain::snapshot::snapshot_info::SnapshotInfo;
use tokio::sync::mpsc::UnboundedSender;
use tokio_util::sync::CancellationToken;

use crate::ports::Ports;
use crate::ports::clock::Clock;
use crate::ports::history_repository::HistoryRepository;
use crate::ports::id_generator::IdGenerator;
use crate::ports::repository::{Repository, RepositoryError};
use crate::use_cases::this_computer::ThisComputer;
use crate::use_cases::{EntityKind, LookupError, find_existing};
use destination::DestinationLayout;
use execution::{Execution, ExecutionEnd};
pub use sync::{SyncOutcome, WaitingSync};

/// Something that happened during a run, in the order it happened.
#[derive(Debug, Clone, PartialEq)]
pub enum RunEvent {
    /// The run started writing to a destination.
    DestinationStarted {
        /// The running plan.
        plan_id: BackupPlanId,
        /// The destination.
        destination: Destination,
        /// Whether the run continues an unfinished snapshot there.
        is_resumed: bool,
    },
    /// The snapshot on a destination made progress.
    Progress(RunProgress),
    /// A destination is done, with its finished history record.
    DestinationFinished(ExecutionRecord),
    /// The run didn't start, with the record of the skipped run.
    Skipped(ExecutionRecord),
}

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

/// Which of a plan's destinations a run writes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunScope {
    /// Every destination, e.g. for "Backup Now" and schedules.
    AllDestinations,
    /// Only the destinations on this drive, because it was just plugged in.
    OnlyDrive(BackupPlaceId),
}

/// A plan's newest finished snapshot on one destination, for opening it in a file manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewestSnapshot {
    /// The destination.
    pub destination: Destination,
    /// Whether the destination is available right now.
    pub is_reachable: bool,
    /// The snapshot's folder, `None` without a finished snapshot.
    pub snapshot_folder: Option<AbsolutePath>,
}

/// Reasons a run could not even start.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BackupRunError {
    /// The plan doesn't exist.
    #[error("{0:?} not found")]
    NotFound(EntityKind),
    /// The storage failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl From<LookupError> for BackupRunError {
    fn from(error: LookupError) -> Self {
        match error {
            LookupError::NotFound(kind) => Self::NotFound(kind),
            LookupError::Repository(error) => Self::Repository(error),
        }
    }
}

/// Runs backup plans on top of the ports.
pub struct BackupRun<P: Ports> {
    ports: Arc<P>,
    found: Mutex<Found>,
}

/// Plan folders and snapshot infos found before, so looking again for a waiting sync reads less.
#[derive(Default)]
struct Found {
    /// The plan's folder below each destination root, checked by its marker before it is used.
    plan_folders: HashMap<(BackupPlanId, AbsolutePath), AbsolutePath>,
    /// Infos of finished snapshots, which never change.
    snapshot_infos: HashMap<AbsolutePath, SnapshotInfo>,
    /// Whether the first snapshot holds other files than the second.
    differing_contents: HashMap<(AbsolutePath, AbsolutePath), bool>,
}

impl<P: Ports> BackupRun<P> {
    /// Creates the use case on top of the given ports.
    pub fn new(ports: Arc<P>) -> Self {
        Self {
            ports,
            found: Mutex::default(),
        }
    }

    fn found(&self) -> MutexGuard<'_, Found> {
        // A panic while holding the lock leaves nothing half changed, so the data stays usable.
        self.found.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes a snapshot to every destination and returns a history record for each one that started.
    ///
    /// Cancelling `stop` keeps the unfinished snapshot for the next run and starts no further destinations.
    /// A scheduled or drive-triggered run is skipped while another computer's newer backup waits to be
    /// synced, because a backup now would bury it under this computer's older files.
    pub async fn run(
        &self,
        plan_id: BackupPlanId,
        trigger: RunTrigger,
        scope: RunScope,
        events: UnboundedSender<RunEvent>,
        stop: CancellationToken,
    ) -> Result<Vec<ExecutionRecord>, BackupRunError> {
        let plan = self.load_plan(plan_id).await?;
        let computer = ThisComputer::new(self.ports.clone()).identify().await?;
        if matches!(trigger, RunTrigger::Schedule | RunTrigger::UsbDrive)
            && self.is_sync_waiting(&plan, computer.id).await?
        {
            let skipped = ExecutionRecord::skipped(
                ExecutionRecordId::from_uuid(self.ports.id_generator().new_uuid()),
                plan_id,
                trigger,
                self.ports.clock().now().timestamp(),
                SkipReason::NewerBackupFromAnotherComputer,
            );
            self.ports.history().save(&skipped).await?;
            // A dropped receiver only means nobody watches the run.
            let _ = events.send(RunEvent::Skipped(skipped.clone()));
            return Ok(vec![skipped]);
        }

        let mut records = Vec::new();
        for destination in plan.destinations().list() {
            if stop.is_cancelled() {
                break;
            }
            if let RunScope::OnlyDrive(device_id) = scope
                && !destination.is_at(device_id)
            {
                continue;
            }
            let target = Target {
                plan: &plan,
                computer: &computer,
                destination,
                events: &events,
                stop: &stop,
            };
            records.push(
                self.run_on_destination(&target, plan.sources(), trigger)
                    .await?,
            );
        }
        Ok(records)
    }

    /// Deletes the plan's unfinished snapshots on every reachable destination, so the next run starts over.
    ///
    /// The latest history record of each of those destinations no longer counts as resumable.
    /// A destination that isn't reachable keeps its unfinished snapshot and stays resumable.
    pub async fn discard_unfinished_snapshots(
        &self,
        plan_id: BackupPlanId,
    ) -> Result<(), BackupRunError> {
        let plan = self.load_plan(plan_id).await?;
        let computer = ThisComputer::new(self.ports.clone()).identify().await?;
        for destination in plan.destinations().list() {
            if !self
                .discard_unfinished_snapshots_on(plan.id(), destination, computer.id)
                .await
            {
                continue;
            }
            let latest = self
                .ports
                .history()
                .latest_for_destination(plan.id(), destination)
                .await?;
            if let Some(mut latest) = latest
                && latest.leaves_resumable_snapshot()
            {
                latest.discard_unfinished_snapshot();
                self.ports.history().save(&latest).await?;
            }
        }
        Ok(())
    }

    /// The newest finished snapshot of the plan on each destination. Unlike a run, it deletes nothing.
    pub async fn newest_snapshots(
        &self,
        plan_id: BackupPlanId,
    ) -> Result<Vec<NewestSnapshot>, BackupRunError> {
        let plan = self.load_plan(plan_id).await?;
        let mut folders = Vec::new();
        for destination in plan.destinations().list() {
            folders.push(self.newest_snapshot_on(plan.id(), destination).await);
        }
        Ok(folders)
    }

    /// The newest record of the plan on each destination, in the plan's order, leaving out destinations without any.
    pub async fn latest_records(
        &self,
        plan_id: BackupPlanId,
    ) -> Result<Vec<ExecutionRecord>, BackupRunError> {
        let plan = self.load_plan(plan_id).await?;
        let mut records = Vec::new();
        for destination in plan.destinations().list() {
            records.extend(
                self.ports
                    .history()
                    .latest_for_destination(plan.id(), destination)
                    .await?,
            );
        }
        Ok(records)
    }

    /// A run that failed on a USB drive that was there at the start and is gone now lost its drive.
    ///
    /// That outcome keeps the unfinished snapshot, so plugging the drive in again continues it.
    async fn unless_drive_was_removed(
        &self,
        destination: &Destination,
        outcome: RunOutcome,
    ) -> RunOutcome {
        let is_on_drive = self
            .place_of(destination)
            .await
            .is_some_and(|place| place.is_usb_drive());
        let is_usb_failure = is_on_drive && matches!(outcome, RunOutcome::Failed(_));
        if is_usb_failure && self.reachable_root(destination).await.is_none() {
            return RunOutcome::Failed(FailureReason::DeviceRemoved);
        }
        outcome
    }

    async fn load_plan(&self, plan_id: BackupPlanId) -> Result<BackupPlan, BackupRunError> {
        Ok(find_existing(self.ports.plans(), plan_id, EntityKind::Plan).await?)
    }

    async fn run_on_destination(
        &self,
        target: &Target<'_>,
        sources: &Sources,
        trigger: RunTrigger,
    ) -> Result<ExecutionRecord, RepositoryError> {
        let layout = self.inspect_destination(target).await;
        let is_resumed = matches!(&layout, Ok(layout) if layout.resumable_snapshot.is_some());
        let resumed_from = match &layout {
            Ok(layout) if layout.resumable_snapshot.is_some() => {
                self.first_attempt_of_unfinished_snapshot(target).await?
            }
            _ => None,
        };
        let mut record = ExecutionRecord::start(
            ExecutionRecordId::from_uuid(self.ports.id_generator().new_uuid()),
            target.plan.id(),
            target.destination.clone(),
            trigger,
            self.ports.clock().now().timestamp(),
            resumed_from,
        );
        self.ports.history().save(&record).await?;
        target.announce(RunEvent::DestinationStarted {
            plan_id: target.plan.id(),
            destination: target.destination.clone(),
            is_resumed,
        });

        let (outcome, statistics) = match layout {
            Ok(layout) => {
                let (outcome, statistics) = self.write_snapshot(target, sources, layout).await;
                let outcome = self
                    .unless_drive_was_removed(target.destination, outcome)
                    .await;
                (outcome, statistics)
            }
            Err(reason) => (RunOutcome::Failed(reason), RunStatistics::default()),
        };

        // A clock set back during the run must not make the record invalid.
        let finished_at = self
            .ports
            .clock()
            .now()
            .timestamp()
            .max(record.started_at());
        // A freshly started record can always be finished once.
        let _ = record.finish(outcome, statistics, finished_at);
        self.ports.history().save(&record).await?;
        target.announce(RunEvent::DestinationFinished(record.clone()));
        Ok(record)
    }

    /// The attempt that started the unfinished snapshot, following earlier resumptions back.
    async fn first_attempt_of_unfinished_snapshot(
        &self,
        target: &Target<'_>,
    ) -> Result<Option<ExecutionRecordId>, RepositoryError> {
        let latest = self
            .ports
            .history()
            .latest_for_destination(target.plan.id(), target.destination)
            .await?;
        Ok(latest
            .filter(|record| record.outcome().is_none() || record.leaves_resumable_snapshot())
            .map(|record| record.resumed_from().unwrap_or(record.id())))
    }

    /// Writes or continues one snapshot. File system problems become the outcome instead of an error.
    async fn write_snapshot(
        &self,
        target: &Target<'_>,
        sources: &Sources,
        layout: DestinationLayout,
    ) -> (RunOutcome, RunStatistics) {
        let prepared = match self.prepare_snapshot(target, sources, &layout).await {
            Ok(prepared) => prepared,
            Err(early_end) => return early_end,
        };
        let change_counts = prepared.change_plan.change_counts();
        let statistics = |bytes_copied| RunStatistics {
            change_counts,
            bytes_copied,
        };

        let mut execution = Execution::new(target, &prepared, self.ports.clock().now().timestamp());
        match self.execute_all(&mut execution, &prepared).await {
            ExecutionEnd::Completed => {}
            ExecutionEnd::Stopped => {
                return (RunOutcome::Stopped, statistics(execution.bytes_copied()));
            }
            ExecutionEnd::DestinationFull(insufficient) => {
                // A retry would fail the same way, so the space goes back to the user.
                self.discard_unfinished_snapshot(&prepared.unfinished_folder)
                    .await;
                return (
                    RunOutcome::Failed(FailureReason::InsufficientSpace(insufficient)),
                    statistics(execution.bytes_copied()),
                );
            }
        }

        self.finish_manifest(&execution).await;
        let bytes_copied = execution.bytes_copied();
        let failed_files = execution.into_failed_files();
        if let Err(reason) = self
            .finish_snapshot(
                target.plan,
                layout,
                prepared.snapshot,
                &prepared.unfinished_folder,
            )
            .await
        {
            return (RunOutcome::Failed(reason), statistics(bytes_copied));
        }
        (
            RunOutcome::from_failed_files(failed_files),
            statistics(bytes_copied),
        )
    }
}

/// What a run on one destination works on.
struct Target<'run> {
    plan: &'run BackupPlan,
    computer: &'run Computer,
    destination: &'run Destination,
    events: &'run UnboundedSender<RunEvent>,
    stop: &'run CancellationToken,
}

impl Target<'_> {
    fn announce(&self, event: RunEvent) {
        // A dropped receiver only means nobody watches the run.
        let _ = self.events.send(event);
    }
}

#[cfg(test)]
mod tests;
