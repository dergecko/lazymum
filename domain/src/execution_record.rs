//! One entry of a plan's backup history.

use jiff::Timestamp;

use crate::backup_plan::DestinationInsideSource;
use crate::change_plan::ChangeCounts;
use crate::destination_group::Destination;
use crate::ids::{BackupPlanId, ExecutionRecordId};
use crate::relative_path::RelativePath;
use crate::space_requirement::InsufficientSpace;

/// What started a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunTrigger {
    /// The user clicked "Backup Now".
    Manual,
    /// The plan's schedule was due.
    Schedule,
    /// A registered USB drive was plugged in.
    UsbDrive,
}

/// A file that could not be backed up while the rest of the run continued.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedFile {
    /// The file inside its source folder.
    pub relative_path: RelativePath,
    /// Why it failed, shown to the user.
    pub reason: String,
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
    /// Anything else, with a message for the user.
    Unexpected(String),
}

/// Why a run did not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// The plan was already running.
    AlreadyRunning,
}

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunOutcome {
    /// Every file was backed up.
    Success,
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
    /// Files not in the previous snapshot.
    pub files_added: u64,
    /// Files that differ from the previous snapshot.
    pub files_changed: u64,
    /// Files of the previous snapshot that no longer exist in the source.
    pub files_deleted: u64,
    /// Files identical to the previous snapshot.
    pub files_unchanged: u64,
    /// Bytes actually copied.
    pub bytes_copied: u64,
}

impl RunStatistics {
    /// Combines the change counts of a run with the bytes it copied.
    pub fn from_change_counts(change_counts: ChangeCounts, bytes_copied: u64) -> Self {
        let to_u64 = |count: usize| u64::try_from(count).unwrap_or(u64::MAX);
        Self {
            files_added: to_u64(change_counts.files_added),
            files_changed: to_u64(change_counts.files_changed),
            files_deleted: to_u64(change_counts.files_deleted),
            files_unchanged: to_u64(change_counts.files_unchanged),
            bytes_copied,
        }
    }
}

/// Reasons a record can't be finished.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExecutionRecordError {
    /// The record already has an outcome.
    #[error("the run has already finished")]
    AlreadyFinished,
    /// The finish time lies before the start time.
    #[error("a run can't finish before it started")]
    FinishedBeforeStart,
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
    completion: Option<Completion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Completion {
    finished_at: Timestamp,
    outcome: RunOutcome,
    statistics: RunStatistics,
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
            completion: None,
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
            completion: Some(Completion {
                finished_at: skipped_at,
                outcome: RunOutcome::Skipped(reason),
                statistics: RunStatistics::default(),
            }),
        }
    }

    /// Records how the run ended.
    pub fn finish(
        &mut self,
        outcome: RunOutcome,
        statistics: RunStatistics,
        finished_at: Timestamp,
    ) -> Result<(), ExecutionRecordError> {
        if self.completion.is_some() {
            return Err(ExecutionRecordError::AlreadyFinished);
        }
        if finished_at < self.started_at {
            return Err(ExecutionRecordError::FinishedBeforeStart);
        }
        self.completion = Some(Completion {
            finished_at,
            outcome,
            statistics,
        });
        Ok(())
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::absolute_path::absolute_path;
    use test_case::test_case;
    use uuid::Uuid;

    fn at_second(second: i64) -> Timestamp {
        Timestamp::from_second(1_774_692_000 + second).unwrap()
    }

    fn running_record() -> ExecutionRecord {
        ExecutionRecord::start(
            ExecutionRecordId::from_uuid(Uuid::nil()),
            BackupPlanId::from_uuid(Uuid::nil()),
            Destination::LocalFolder {
                path: absolute_path("/mnt/nas"),
            },
            RunTrigger::Manual,
            at_second(0),
            None,
        )
    }

    fn failed_file(path: &str) -> FailedFile {
        FailedFile {
            relative_path: RelativePath::new(path).unwrap(),
            reason: "file is locked".to_string(),
        }
    }

    fn statistics() -> RunStatistics {
        RunStatistics {
            files_added: 1,
            bytes_copied: 100,
            ..RunStatistics::default()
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
    fn should_reject_finish_time_before_start_time() {
        let mut record = running_record();

        let result = record.finish(RunOutcome::Success, statistics(), at_second(-1));

        assert_eq!(result, Err(ExecutionRecordError::FinishedBeforeStart));
        assert_eq!(record.outcome(), None);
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
            Destination::LocalFolder {
                path: absolute_path("/mnt/nas"),
            },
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

    #[test]
    fn should_build_statistics_from_change_counts() {
        let change_counts = ChangeCounts {
            files_added: 1,
            files_changed: 2,
            files_deleted: 3,
            files_unchanged: 4,
        };

        assert_eq!(
            RunStatistics::from_change_counts(change_counts, 500),
            RunStatistics {
                files_added: 1,
                files_changed: 2,
                files_deleted: 3,
                files_unchanged: 4,
                bytes_copied: 500,
            }
        );
    }
}
