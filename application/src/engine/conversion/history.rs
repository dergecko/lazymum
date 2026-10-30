//! Conversions of history entries, outcomes, file problems, progress and backup folders.

use api::views::{
    CannotStoreReasonView, FailedFileView, FailureView, FileProblemView, HistoryEntryView,
    NewestSnapshotView, OutcomeView, PlanHealthView, ProgressView, SkipReasonView, StatisticsView,
    TriggerView,
};
use domain::run::execution_record::{
    ExecutionRecord, FailedFile, FailureReason, FileProblem, RunOutcome, RunStatistics, RunTrigger,
    SkipReason,
};
use domain::run::plan_health::PlanHealth;
use domain::run::progress::Progress;
use domain::snapshot::change_plan::CannotStoreReason;

use super::ToView;
use crate::use_cases::backup_run::NewestSnapshot;

impl ToView for NewestSnapshot {
    type View = NewestSnapshotView;

    fn to_view(&self) -> NewestSnapshotView {
        NewestSnapshotView {
            destination: self.destination.to_view(),
            is_reachable: self.is_reachable,
            snapshot_folder: self.snapshot_folder.as_ref().map(ToView::to_view),
        }
    }
}

impl ToView for RunTrigger {
    type View = TriggerView;

    fn to_view(&self) -> TriggerView {
        match self {
            RunTrigger::Manual => TriggerView::Manual,
            RunTrigger::Schedule => TriggerView::Schedule,
            RunTrigger::UsbDrive => TriggerView::UsbDrive,
            RunTrigger::Sync => TriggerView::Sync,
        }
    }
}

impl ToView for CannotStoreReason {
    type View = CannotStoreReasonView;

    fn to_view(&self) -> CannotStoreReasonView {
        match *self {
            CannotStoreReason::ExceedsMaximumFileSize {
                maximum_file_size_in_bytes,
            } => CannotStoreReasonView::ExceedsMaximumFileSize {
                maximum_file_size_in_bytes,
            },
            CannotStoreReason::SymbolicLinksNotSupported => {
                CannotStoreReasonView::SymbolicLinksNotSupported
            }
        }
    }
}

impl ToView for FileProblem {
    type View = FileProblemView;

    fn to_view(&self) -> FileProblemView {
        match self {
            FileProblem::PermissionDenied => FileProblemView::PermissionDenied,
            FileProblem::NotFound => FileProblemView::NotFound,
            FileProblem::NoSpaceLeft => FileProblemView::NoSpaceLeft,
            FileProblem::AlreadyExists => FileProblemView::AlreadyExists,
            FileProblem::CannotStore(reason) => FileProblemView::CannotStore {
                reason: reason.to_view(),
            },
            FileProblem::Other(message) => FileProblemView::Other {
                message: message.clone(),
            },
        }
    }
}

impl ToView for FailedFile {
    type View = FailedFileView;

    fn to_view(&self) -> FailedFileView {
        FailedFileView {
            relative_path: self.relative_path.as_str().to_string(),
            problem: self.problem.to_view(),
        }
    }
}

impl ToView for FailureReason {
    type View = FailureView;

    fn to_view(&self) -> FailureView {
        match self {
            FailureReason::InsufficientSpace(insufficient) => FailureView::InsufficientSpace {
                required_bytes: insufficient.required_bytes,
                available_bytes: insufficient.available_bytes,
            },
            FailureReason::DestinationUnreachable => FailureView::DestinationUnreachable,
            FailureReason::DeviceRemoved => FailureView::DeviceRemoved,
            FailureReason::DestinationInsideSource(inside) => {
                FailureView::DestinationInsideSource {
                    destination: inside.destination.to_view(),
                    source_folder: inside.source_folder.to_view(),
                }
            }
            FailureReason::FileSystem { path, problem } => FailureView::FileSystem {
                path: path.clone(),
                problem: problem.to_view(),
            },
        }
    }
}

impl ToView for SkipReason {
    type View = SkipReasonView;

    fn to_view(&self) -> SkipReasonView {
        match self {
            SkipReason::AlreadyRunning => SkipReasonView::AlreadyRunning,
            SkipReason::NewerBackupFromAnotherComputer => {
                SkipReasonView::NewerBackupFromAnotherComputer
            }
        }
    }
}

impl ToView for RunOutcome {
    type View = OutcomeView;

    fn to_view(&self) -> OutcomeView {
        match self {
            RunOutcome::Success => OutcomeView::Success,
            RunOutcome::PartialFailure { failed_files } => OutcomeView::PartialFailure {
                failed_files: failed_files.to_view(),
            },
            RunOutcome::Failed(reason) => OutcomeView::Failed {
                reason: reason.to_view(),
            },
            RunOutcome::NothingChanged => OutcomeView::NothingChanged,
            RunOutcome::Stopped => OutcomeView::Stopped,
            RunOutcome::Interrupted => OutcomeView::Interrupted,
            RunOutcome::Skipped(reason) => OutcomeView::Skipped {
                reason: reason.to_view(),
            },
        }
    }
}

impl ToView for RunStatistics {
    type View = StatisticsView;

    fn to_view(&self) -> StatisticsView {
        StatisticsView {
            files_added: self.change_counts.files_added,
            files_changed: self.change_counts.files_changed,
            files_deleted: self.change_counts.files_deleted,
            files_unchanged: self.change_counts.files_unchanged,
            bytes_copied: self.bytes_copied,
        }
    }
}

impl ToView for ExecutionRecord {
    type View = HistoryEntryView;

    fn to_view(&self) -> HistoryEntryView {
        HistoryEntryView {
            id: self.id().to_view(),
            plan_id: self.plan_id().to_view(),
            destination: self.destination().map(ToView::to_view),
            trigger: self.trigger().to_view(),
            started_at: self.started_at(),
            finished_at: self.finished_at(),
            resumed_from: self.resumed_from().map(|id| id.to_view()),
            outcome: self.outcome().map(ToView::to_view),
            is_backed_up: self.outcome().is_some_and(RunOutcome::backs_up_everything),
            statistics: self.statistics().map(|statistics| statistics.to_view()),
            leaves_resumable_snapshot: self.leaves_resumable_snapshot(),
            is_unfinished_snapshot_discarded: self.is_unfinished_snapshot_discarded(),
            replaced_local_files: self
                .replaced_local_files()
                .iter()
                .map(|path| path.as_str().to_string())
                .collect(),
        }
    }
}

impl ToView for Progress {
    type View = ProgressView;

    fn to_view(&self) -> ProgressView {
        ProgressView {
            files_completed: self.files_completed,
            total_files: self.total_files,
            bytes_copied: self.bytes_copied,
            total_bytes: self.total_bytes,
            percent_complete: self.percent_complete,
            estimated_time_remaining_in_seconds: self
                .estimated_time_remaining
                .map(|remaining| u64::try_from(remaining.as_secs()).unwrap_or(0)),
        }
    }
}

impl ToView for PlanHealth {
    type View = PlanHealthView;

    fn to_view(&self) -> PlanHealthView {
        match *self {
            Self::NotBackedUpYet => PlanHealthView::NotBackedUpYet,
            Self::Running => PlanHealthView::Running,
            Self::BackedUp => PlanHealthView::BackedUp,
            Self::NeedsAttention {
                backed_up_destinations,
                destinations,
            } => PlanHealthView::NeedsAttention {
                backed_up_destinations: count(backed_up_destinations),
                destinations: count(destinations),
            },
            Self::Failed => PlanHealthView::Failed,
        }
    }
}

/// A destination count as sent to the user interface, which a plan never comes close to exceeding.
fn count(number: usize) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {

    use api::ids as api_ids;

    use api::views::{
        CannotStoreReasonView, FailedFileView, FileProblemView, HistoryEntryView, OutcomeView,
        ProgressView, StatisticsView, TriggerView,
    };

    use domain::ids::{BackupPlanId, ExecutionRecordId};

    use domain::relative_path::RelativePath;
    use domain::run::execution_record::{
        ExecutionRecord, FailedFile, FileProblem, RunOutcome, RunStatistics, RunTrigger,
    };
    use domain::run::progress::Progress;
    use domain::snapshot::change_plan::{CannotStoreReason, ChangeCounts};

    use jiff::{SignedDuration, Timestamp};

    use uuid::Uuid;

    use super::*;

    use crate::testing::places::{folder_destination, folder_destination_view};
    use test_case::test_case;

    #[test]
    fn should_show_a_history_entry_with_its_outcome_and_statistics() {
        let mut record = ExecutionRecord::start(
            ExecutionRecordId::from_uuid(Uuid::from_u128(5)),
            BackupPlanId::from_uuid(Uuid::from_u128(3)),
            folder_destination("/mnt/nas"),
            RunTrigger::UsbDrive,
            Timestamp::from_second(1_778_572_800).unwrap(),
            Some(ExecutionRecordId::from_uuid(Uuid::from_u128(4))),
        );
        let failed_files = vec![FailedFile {
            relative_path: RelativePath::new("home/anna/movie.mkv").unwrap(),
            problem: FileProblem::CannotStore(CannotStoreReason::SymbolicLinksNotSupported),
        }];
        let statistics = RunStatistics {
            change_counts: ChangeCounts {
                files_added: 1,
                files_changed: 2,
                files_deleted: 3,
                files_unchanged: 4,
            },
            bytes_copied: 500,
        };
        record
            .finish(
                RunOutcome::PartialFailure { failed_files },
                statistics,
                Timestamp::from_second(1_778_572_860).unwrap(),
            )
            .unwrap();

        assert_eq!(
            record.to_view(),
            HistoryEntryView {
                id: api_ids::ExecutionRecordId(Uuid::from_u128(5)),
                plan_id: api_ids::BackupPlanId(Uuid::from_u128(3)),
                destination: Some(folder_destination_view("/mnt/nas")),
                trigger: TriggerView::UsbDrive,
                started_at: Timestamp::from_second(1_778_572_800).unwrap(),
                finished_at: Some(Timestamp::from_second(1_778_572_860).unwrap()),
                resumed_from: Some(api_ids::ExecutionRecordId(Uuid::from_u128(4))),
                outcome: Some(OutcomeView::PartialFailure {
                    failed_files: vec![FailedFileView {
                        relative_path: "home/anna/movie.mkv".to_string(),
                        problem: FileProblemView::CannotStore {
                            reason: CannotStoreReasonView::SymbolicLinksNotSupported
                        },
                    }]
                }),
                is_backed_up: false,
                statistics: Some(StatisticsView {
                    files_added: 1,
                    files_changed: 2,
                    files_deleted: 3,
                    files_unchanged: 4,
                    bytes_copied: 500,
                }),
                leaves_resumable_snapshot: false,
                is_unfinished_snapshot_discarded: false,
                replaced_local_files: Vec::new(),
            }
        );
    }

    #[test]
    fn should_show_progress_with_whole_seconds_remaining() {
        let progress = Progress {
            files_completed: 3,
            total_files: 10,
            bytes_copied: 300,
            total_bytes: 1000,
            percent_complete: 30.0,
            estimated_time_remaining: Some(SignedDuration::from_secs(7)),
        };

        assert_eq!(
            progress.to_view(),
            ProgressView {
                files_completed: 3,
                total_files: 10,
                bytes_copied: 300,
                total_bytes: 1000,
                percent_complete: 30.0,
                estimated_time_remaining_in_seconds: Some(7),
            }
        );
    }

    #[test_case(RunOutcome::Stopped, true ; "stopped")]
    #[test_case(RunOutcome::Success, false ; "success")]
    fn should_tell_whether_a_history_entry_leaves_a_resumable_snapshot(
        outcome: RunOutcome,
        expected: bool,
    ) {
        let mut record = ExecutionRecord::start(
            ExecutionRecordId::from_uuid(Uuid::from_u128(5)),
            BackupPlanId::from_uuid(Uuid::from_u128(3)),
            folder_destination("/mnt/nas"),
            RunTrigger::Manual,
            Timestamp::from_second(1_778_572_800).unwrap(),
            None,
        );
        record
            .finish(
                outcome,
                RunStatistics::default(),
                Timestamp::from_second(1_778_572_860).unwrap(),
            )
            .unwrap();

        assert_eq!(record.to_view().leaves_resumable_snapshot, expected);
    }
}
