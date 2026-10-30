//! One entry of a plan's backup history.

use std::path::PathBuf;

use jiff::Timestamp;

use crate::configuration::backup_plan::DestinationInsideSource;
use crate::configuration::destinations::Destination;
use crate::ids::{BackupPlanId, ExecutionRecordId};
use crate::relative_path::RelativePath;
use crate::snapshot::change_plan::{CannotStoreReason, ChangeCounts};
use crate::snapshot::snapshot_id::SnapshotId;
use crate::snapshot::space_requirement::InsufficientSpace;

/// What started a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunTrigger {
    /// The user clicked "Backup Now".
    Manual,
    /// The plan's schedule was due.
    Schedule,
    /// A registered USB drive was plugged in.
    UsbDrive,
    /// The user brought another computer's newest backup onto this one.
    Sync,
}

impl RunTrigger {
    /// Whether the run started without the user asking for it.
    pub fn is_automatic(self) -> bool {
        matches!(self, Self::Schedule | Self::UsbDrive)
    }
}

/// What went wrong with a single file. The user interface turns it into text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileProblem {
    /// The operating system refused access, e.g. because the file is locked.
    PermissionDenied,
    /// The file disappeared while the run was working on it.
    NotFound,
    /// The destination ran out of space.
    NoSpaceLeft,
    /// Something unexpected already existed at the path.
    AlreadyExists,
    /// The destination can't store the file.
    CannotStore(CannotStoreReason),
    /// An operating system error without a better category, with its message.
    Other(String),
}

/// A file that could not be backed up while the rest of the run continued.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedFile {
    /// The file inside the snapshot.
    pub relative_path: RelativePath,
    /// What went wrong.
    pub problem: FileProblem,
}

/// Why a whole run on a destination failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureReason {
    /// The backup doesn't fit, so nothing was written.
    InsufficientSpace(InsufficientSpace),
    /// The destination folder or drive was not available.
    DestinationUnreachable,
    /// The USB drive was unplugged during the run.
    DeviceRemoved,
    /// The destination lies inside a source folder.
    DestinationInsideSource(DestinationInsideSource),
    /// A file system operation on the destination failed.
    FileSystem {
        /// The path the operation failed on.
        path: PathBuf,
        /// What went wrong.
        problem: FileProblem,
    },
}

/// Why a run did not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// The plan was already running.
    AlreadyRunning,
    /// Another computer made a newer backup this computer hasn't synced yet, so a backup would bury it.
    NewerBackupFromAnotherComputer,
}

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunOutcome {
    /// Every file was backed up.
    Success,
    /// Nothing changed since the newest snapshot, so no new one was written.
    NothingChanged,
    /// The snapshot was completed, but some files could not be backed up.
    PartialFailure {
        /// The files that are missing from the snapshot.
        failed_files: Vec<FailedFile>,
    },
    /// No snapshot was completed.
    Failed(FailureReason),
    /// The user stopped the run. The unfinished snapshot is kept and the next run resumes it.
    Stopped,
    /// The app was closed or crashed during the run, found at the next start. Resumable like `Stopped`.
    Interrupted,
    /// The run never started.
    Skipped(SkipReason),
}

impl RunOutcome {
    /// `Success` without failed files, otherwise `PartialFailure`.
    pub fn from_failed_files(failed_files: Vec<FailedFile>) -> Self {
        if failed_files.is_empty() {
            Self::Success
        } else {
            Self::PartialFailure { failed_files }
        }
    }

    /// Whether the destination holds every current file afterwards, so nothing needs the user.
    pub fn backs_up_everything(&self) -> bool {
        matches!(self, Self::Success | Self::NothingChanged)
    }

    /// Whether the destination holds a complete snapshot of the sources afterwards, new or not.
    pub fn completes_snapshot(&self) -> bool {
        matches!(
            self,
            Self::Success | Self::NothingChanged | Self::PartialFailure { .. }
        )
    }

    /// Whether the run left an unfinished snapshot that the next run resumes.
    pub fn leaves_resumable_snapshot(&self) -> bool {
        matches!(
            self,
            Self::Stopped | Self::Interrupted | Self::Failed(FailureReason::DeviceRemoved)
        )
    }
}

/// File and byte counts of a run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunStatistics {
    /// Changes relative to the previous snapshot, the same for every attempt of a snapshot.
    pub change_counts: ChangeCounts,
    /// Bytes copied by this attempt only.
    pub bytes_copied: u64,
}

/// Reasons a record can't be finished.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExecutionRecordError {
    /// The record already has an outcome.
    #[error("the run has already finished")]
    AlreadyFinished,
}

/// One run of a plan on one destination, or a skipped run of the whole plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionRecord {
    id: ExecutionRecordId,
    plan_id: BackupPlanId,
    destination: Option<Destination>,
    trigger: RunTrigger,
    started_at: Timestamp,
    resumed_from: Option<ExecutionRecordId>,
    synced_snapshot: Option<SnapshotId>,
    completion: Option<Completion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Completion {
    finished_at: Timestamp,
    outcome: RunOutcome,
    statistics: RunStatistics,
    /// The user threw away the unfinished snapshot this run left, so the next run starts over.
    is_unfinished_snapshot_discarded: bool,
    /// Files a sync replaced that had changed both here and on the other computer.
    replaced_local_files: Vec<RelativePath>,
}

impl ExecutionRecord {
    /// Records the start of a run on a destination. `resumed_from` is the attempt whose snapshot it continues.
    pub fn start(
        id: ExecutionRecordId,
        plan_id: BackupPlanId,
        destination: Destination,
        trigger: RunTrigger,
        started_at: Timestamp,
        resumed_from: Option<ExecutionRecordId>,
    ) -> Self {
        Self {
            id,
            plan_id,
            destination: Some(destination),
            trigger,
            started_at,
            resumed_from,
            synced_snapshot: None,
            completion: None,
        }
    }

    /// Records the start of a sync bringing the snapshot `synced_snapshot` of another computer onto this one.
    pub fn start_sync(
        id: ExecutionRecordId,
        plan_id: BackupPlanId,
        destination: Destination,
        started_at: Timestamp,
        synced_snapshot: SnapshotId,
    ) -> Self {
        Self {
            synced_snapshot: Some(synced_snapshot),
            ..Self::start(id, plan_id, destination, RunTrigger::Sync, started_at, None)
        }
    }

    /// Records a run of the whole plan that never started.
    pub fn skipped(
        id: ExecutionRecordId,
        plan_id: BackupPlanId,
        trigger: RunTrigger,
        skipped_at: Timestamp,
        reason: SkipReason,
    ) -> Self {
        Self {
            id,
            plan_id,
            destination: None,
            trigger,
            started_at: skipped_at,
            resumed_from: None,
            synced_snapshot: None,
            completion: Some(Completion {
                finished_at: skipped_at,
                outcome: RunOutcome::Skipped(reason),
                statistics: RunStatistics::default(),
                is_unfinished_snapshot_discarded: false,
                replaced_local_files: Vec::new(),
            }),
        }
    }

    /// Whether the plan's schedule counts from this run.
    ///
    /// Any completed backup counts, so a manual one restarts an interval. Any scheduled attempt counts,
    /// so a failing destination is retried at the next slot instead of right away. A sync is no backup.
    pub fn counts_for_schedule(&self) -> bool {
        self.trigger == RunTrigger::Schedule
            || (self.trigger != RunTrigger::Sync
                && self.outcome().is_some_and(RunOutcome::completes_snapshot))
    }

    /// Records how the run ended. A finish time before the start, from a clock set back, counts as the start.
    pub fn finish(
        &mut self,
        outcome: RunOutcome,
        statistics: RunStatistics,
        finished_at: Timestamp,
    ) -> Result<(), ExecutionRecordError> {
        self.finish_sync(outcome, statistics, Vec::new(), finished_at)
    }

    /// Records how a sync ended, with the files it replaced that had changed on both computers.
    pub fn finish_sync(
        &mut self,
        outcome: RunOutcome,
        statistics: RunStatistics,
        replaced_local_files: Vec<RelativePath>,
        finished_at: Timestamp,
    ) -> Result<(), ExecutionRecordError> {
        if self.completion.is_some() {
            return Err(ExecutionRecordError::AlreadyFinished);
        }
        self.completion = Some(Completion {
            finished_at: finished_at.max(self.started_at),
            outcome,
            statistics,
            is_unfinished_snapshot_discarded: false,
            replaced_local_files,
        });
        Ok(())
    }

    /// Whether the run left an unfinished snapshot that the next run continues.
    pub fn leaves_resumable_snapshot(&self) -> bool {
        self.completion.as_ref().is_some_and(|completion| {
            !completion.is_unfinished_snapshot_discarded
                && completion.outcome.leaves_resumable_snapshot()
        })
    }

    /// The attempt that started the unfinished snapshot this run is part of, `None` when it left none.
    ///
    /// A record without an outcome counts too, because the app closed while it ran.
    pub fn unfinished_snapshot_origin(&self) -> Option<ExecutionRecordId> {
        (self.completion.is_none() || self.leaves_resumable_snapshot())
            .then(|| self.resumed_from.unwrap_or(self.id))
    }

    /// Whether the user threw away the unfinished snapshot this run left.
    pub fn is_unfinished_snapshot_discarded(&self) -> bool {
        self.completion
            .as_ref()
            .is_some_and(|completion| completion.is_unfinished_snapshot_discarded)
    }

    /// Records that the user threw away the unfinished snapshot. Changes nothing for a run that left none.
    pub fn discard_unfinished_snapshot(&mut self) {
        if self.leaves_resumable_snapshot()
            && let Some(completion) = self.completion.as_mut()
        {
            completion.is_unfinished_snapshot_discarded = true;
        }
    }

    /// The record's id.
    pub fn id(&self) -> ExecutionRecordId {
        self.id
    }

    /// The plan that ran.
    pub fn plan_id(&self) -> BackupPlanId {
        self.plan_id
    }

    /// The destination written to. `None` for skipped runs of the whole plan.
    pub fn destination(&self) -> Option<&Destination> {
        self.destination.as_ref()
    }

    /// What started the run.
    pub fn trigger(&self) -> RunTrigger {
        self.trigger
    }

    /// When the run started.
    pub fn started_at(&self) -> Timestamp {
        self.started_at
    }

    /// The earlier attempt whose unfinished snapshot this run continues, if any.
    pub fn resumed_from(&self) -> Option<ExecutionRecordId> {
        self.resumed_from
    }

    /// The other computer's snapshot a sync brought onto this one. `None` for backups.
    pub fn synced_snapshot(&self) -> Option<SnapshotId> {
        self.synced_snapshot
    }

    /// When the run ended. `None` while it is running.
    pub fn finished_at(&self) -> Option<Timestamp> {
        self.completion
            .as_ref()
            .map(|completion| completion.finished_at)
    }

    /// How the run ended. `None` while it is running.
    pub fn outcome(&self) -> Option<&RunOutcome> {
        self.completion
            .as_ref()
            .map(|completion| &completion.outcome)
    }

    /// File and byte counts. `None` while it is running.
    pub fn statistics(&self) -> Option<RunStatistics> {
        self.completion
            .as_ref()
            .map(|completion| completion.statistics)
    }

    /// Files a sync replaced that had changed both here and on the other computer. Empty for backups.
    pub fn replaced_local_files(&self) -> &[RelativePath] {
        self.completion
            .as_ref()
            .map_or(&[], |completion| &completion.replaced_local_files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{at_second, destination, relative_path};
    use test_case::test_case;
    use uuid::Uuid;

    fn running_record() -> ExecutionRecord {
        ExecutionRecord::start(
            ExecutionRecordId::from_uuid(Uuid::nil()),
            BackupPlanId::from_uuid(Uuid::nil()),
            destination(1, None),
            RunTrigger::Manual,
            at_second(0),
            None,
        )
    }

    fn failed_file(path: &str) -> FailedFile {
        FailedFile {
            relative_path: relative_path(path),
            problem: FileProblem::PermissionDenied,
        }
    }

    fn statistics() -> RunStatistics {
        RunStatistics {
            change_counts: ChangeCounts {
                files_added: 1,
                ..ChangeCounts::default()
            },
            bytes_copied: 100,
        }
    }

    #[test]
    fn should_be_running_after_start() {
        let record = running_record();

        assert_eq!(record.outcome(), None);
        assert_eq!(record.finished_at(), None);
    }

    #[test]
    fn should_record_outcome_statistics_and_finish_time() {
        let mut record = running_record();

        record
            .finish(RunOutcome::Success, statistics(), at_second(30))
            .unwrap();

        assert_eq!(record.outcome(), Some(&RunOutcome::Success));
        assert_eq!(record.statistics(), Some(statistics()));
        assert_eq!(record.finished_at(), Some(at_second(30)));
    }

    #[test]
    fn should_reject_finishing_twice() {
        let mut record = running_record();
        record
            .finish(RunOutcome::Success, statistics(), at_second(30))
            .unwrap();

        let result = record.finish(RunOutcome::Stopped, statistics(), at_second(40));

        assert_eq!(result, Err(ExecutionRecordError::AlreadyFinished));
        assert_eq!(record.outcome(), Some(&RunOutcome::Success));
    }

    #[test]
    fn should_finish_at_the_start_when_the_clock_went_back() {
        let mut record = running_record();

        record
            .finish(RunOutcome::Success, statistics(), at_second(-1))
            .unwrap();

        assert_eq!(record.finished_at(), Some(record.started_at()));
    }

    #[test]
    fn should_create_skipped_record_that_is_already_finished() {
        let record = ExecutionRecord::skipped(
            ExecutionRecordId::from_uuid(Uuid::nil()),
            BackupPlanId::from_uuid(Uuid::nil()),
            RunTrigger::Schedule,
            at_second(10),
            SkipReason::AlreadyRunning,
        );

        assert_eq!(
            record.outcome(),
            Some(&RunOutcome::Skipped(SkipReason::AlreadyRunning))
        );
        assert_eq!(record.destination(), None);
        assert_eq!(record.started_at(), at_second(10));
        assert_eq!(record.finished_at(), Some(at_second(10)));
        assert_eq!(record.statistics(), Some(RunStatistics::default()));
    }

    #[test_case(Vec::new(), RunOutcome::Success ; "success without failed files")]
    #[test_case(vec![failed_file("mail.pst")], RunOutcome::PartialFailure { failed_files: vec![failed_file("mail.pst")] } ; "partial failure with failed files")]
    fn should_derive_outcome_from_failed_files(
        failed_files: Vec<FailedFile>,
        expected: RunOutcome,
    ) {
        assert_eq!(RunOutcome::from_failed_files(failed_files), expected);
    }

    #[test]
    fn should_link_resumed_run_to_the_attempt_that_started_the_snapshot() {
        let first_attempt = ExecutionRecordId::from_uuid(Uuid::from_u128(1));

        let record = ExecutionRecord::start(
            ExecutionRecordId::from_uuid(Uuid::from_u128(2)),
            BackupPlanId::from_uuid(Uuid::nil()),
            destination(1, None),
            RunTrigger::UsbDrive,
            at_second(100),
            Some(first_attempt),
        );

        assert_eq!(record.resumed_from(), Some(first_attempt));
        assert_eq!(running_record().resumed_from(), None);
    }

    #[test_case(RunOutcome::Stopped, true ; "stopped by the user")]
    #[test_case(RunOutcome::Interrupted, true ; "interrupted by closing the app")]
    #[test_case(RunOutcome::Failed(FailureReason::DeviceRemoved), true ; "usb drive removed")]
    #[test_case(RunOutcome::Success, false ; "success")]
    #[test_case(RunOutcome::PartialFailure { failed_files: vec![failed_file("mail.pst")] }, false ; "partial failure")]
    #[test_case(RunOutcome::Failed(FailureReason::InsufficientSpace(InsufficientSpace { required_bytes: 2, available_bytes: 1 })), false ; "destination full, unfinished snapshot deleted")]
    #[test_case(RunOutcome::Failed(FailureReason::DestinationUnreachable), false ; "destination unreachable")]
    #[test_case(RunOutcome::Skipped(SkipReason::AlreadyRunning), false ; "skipped")]
    fn should_tell_whether_outcome_leaves_resumable_snapshot(outcome: RunOutcome, expected: bool) {
        assert_eq!(outcome.leaves_resumable_snapshot(), expected);
    }

    #[test_case(RunOutcome::Success, true ; "success")]
    #[test_case(RunOutcome::NothingChanged, true ; "nothing changed")]
    #[test_case(RunOutcome::PartialFailure { failed_files: vec![failed_file("mail.pst")] }, false ; "partial failure")]
    #[test_case(RunOutcome::Stopped, false ; "stopped")]
    fn should_tell_whether_an_outcome_backs_up_everything(outcome: RunOutcome, expected: bool) {
        assert_eq!(outcome.backs_up_everything(), expected);
    }

    #[test_case(RunTrigger::Schedule, true ; "schedule")]
    #[test_case(RunTrigger::UsbDrive, true ; "usb drive")]
    #[test_case(RunTrigger::Manual, false ; "manual")]
    #[test_case(RunTrigger::Sync, false ; "sync")]
    fn should_tell_whether_a_trigger_is_automatic(trigger: RunTrigger, expected: bool) {
        assert_eq!(trigger.is_automatic(), expected);
    }

    #[test]
    fn should_start_the_unfinished_snapshot_itself_without_an_earlier_attempt() {
        let stopped = finished_record(RunTrigger::Manual, RunOutcome::Stopped);

        assert_eq!(stopped.unfinished_snapshot_origin(), Some(stopped.id()));
    }

    #[test]
    fn should_trace_the_unfinished_snapshot_back_to_the_attempt_that_started_it() {
        let first_attempt = ExecutionRecordId::from_uuid(Uuid::from_u128(1));
        let running = ExecutionRecord {
            resumed_from: Some(first_attempt),
            ..running_record()
        };

        assert_eq!(running.unfinished_snapshot_origin(), Some(first_attempt));
    }

    #[test_case(RunOutcome::Success ; "success")]
    #[test_case(RunOutcome::Failed(FailureReason::DestinationUnreachable) ; "unreachable")]
    fn should_have_no_unfinished_snapshot_origin_after_a_run_that_left_none(outcome: RunOutcome) {
        let record = finished_record(RunTrigger::Manual, outcome);

        assert_eq!(record.unfinished_snapshot_origin(), None);
    }

    #[test]
    fn should_have_no_unfinished_snapshot_origin_once_it_is_discarded() {
        let mut stopped = finished_record(RunTrigger::Manual, RunOutcome::Stopped);

        stopped.discard_unfinished_snapshot();

        assert_eq!(stopped.unfinished_snapshot_origin(), None);
    }

    #[test]
    fn should_no_longer_be_resumable_once_its_unfinished_snapshot_is_discarded() {
        let mut stopped = finished_record(RunTrigger::Manual, RunOutcome::Stopped);
        assert!(stopped.leaves_resumable_snapshot());

        stopped.discard_unfinished_snapshot();

        assert!(!stopped.leaves_resumable_snapshot());
        assert!(stopped.is_unfinished_snapshot_discarded());
    }

    #[test]
    fn should_ignore_discarding_for_a_run_that_left_nothing_unfinished() {
        let mut succeeded = finished_record(RunTrigger::Manual, RunOutcome::Success);

        succeeded.discard_unfinished_snapshot();

        assert!(!succeeded.is_unfinished_snapshot_discarded());
    }

    fn finished_record(trigger: RunTrigger, outcome: RunOutcome) -> ExecutionRecord {
        let mut record = ExecutionRecord {
            trigger,
            ..running_record()
        };
        record
            .finish(outcome, RunStatistics::default(), at_second(1))
            .unwrap();
        record
    }

    #[test_case(RunTrigger::Manual, RunOutcome::Success, true ; "a manual backup that succeeded")]
    #[test_case(RunTrigger::UsbDrive, RunOutcome::PartialFailure { failed_files: vec![failed_file("mail.pst")] }, true ; "a backup with some files missing")]
    #[test_case(RunTrigger::Manual, RunOutcome::NothingChanged, true ; "a manual backup that found nothing changed")]
    #[test_case(RunTrigger::Sync, RunOutcome::Success, false ; "a successful sync")]
    #[test_case(RunTrigger::Schedule, RunOutcome::Failed(FailureReason::DestinationUnreachable), true ; "a scheduled attempt that failed")]
    #[test_case(RunTrigger::Schedule, RunOutcome::Stopped, true ; "a scheduled attempt that was stopped")]
    #[test_case(RunTrigger::Manual, RunOutcome::Failed(FailureReason::DestinationUnreachable), false ; "a manual attempt that failed")]
    #[test_case(RunTrigger::Manual, RunOutcome::Stopped, false ; "a manual attempt that was stopped")]
    fn should_tell_whether_the_schedule_counts_from_a_run(
        trigger: RunTrigger,
        outcome: RunOutcome,
        expected: bool,
    ) {
        assert_eq!(
            finished_record(trigger, outcome).counts_for_schedule(),
            expected
        );
    }

    #[test]
    fn should_count_a_skipped_scheduled_run_for_the_schedule() {
        let skipped = ExecutionRecord::skipped(
            ExecutionRecordId::from_uuid(Uuid::nil()),
            BackupPlanId::from_uuid(Uuid::nil()),
            RunTrigger::Schedule,
            at_second(0),
            SkipReason::AlreadyRunning,
        );

        assert!(skipped.counts_for_schedule());
    }

    #[test]
    fn should_remember_the_snapshot_a_sync_brought() {
        let snapshot = SnapshotId::new(at_second(5));

        let record = ExecutionRecord::start_sync(
            ExecutionRecordId::from_uuid(Uuid::nil()),
            BackupPlanId::from_uuid(Uuid::nil()),
            destination(1, None),
            at_second(10),
            snapshot,
        );

        assert_eq!(record.trigger(), RunTrigger::Sync);
        assert_eq!(record.synced_snapshot(), Some(snapshot));
        assert_eq!(running_record().synced_snapshot(), None);
    }

    #[test]
    fn should_remember_the_files_a_sync_replaced_that_changed_on_both_computers() {
        let mut record = ExecutionRecord::start_sync(
            ExecutionRecordId::from_uuid(Uuid::nil()),
            BackupPlanId::from_uuid(Uuid::nil()),
            destination(1, None),
            at_second(10),
            SnapshotId::new(at_second(5)),
        );

        record
            .finish_sync(
                RunOutcome::Success,
                RunStatistics::default(),
                vec![relative_path("anna/notes.txt")],
                at_second(20),
            )
            .unwrap();

        assert_eq!(
            record.replaced_local_files(),
            [relative_path("anna/notes.txt")]
        );
        assert_eq!(running_record().replaced_local_files(), []);
    }

    #[test]
    fn should_count_a_scheduled_run_while_it_is_still_running() {
        let running = ExecutionRecord {
            trigger: RunTrigger::Schedule,
            ..running_record()
        };

        assert!(running.counts_for_schedule());
    }
}
