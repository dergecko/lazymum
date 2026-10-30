//! The stored form of history records and how runs ended.

use std::path::PathBuf;

use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_plan::DestinationInsideSource;
use domain::ids::{BackupPlanId, ExecutionRecordId};
use domain::relative_path::RelativePath;
use domain::run::execution_record::{
    ExecutionRecord, FailedFile, FailureReason, FileProblem, RunOutcome, RunStatistics, RunTrigger,
    SkipReason,
};
use domain::snapshot::change_plan::{CannotStoreReason, ChangeCounts};
use domain::snapshot::snapshot_id::SnapshotId;
use domain::snapshot::space_requirement::InsufficientSpace;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{CorruptDocument, DestinationDocument, Document};

#[derive(Serialize, Deserialize)]
pub(in crate::sqlite) struct ExecutionRecordDocument {
    id: Uuid,
    plan_id: Uuid,
    destination: Option<DestinationDocument>,
    trigger: TriggerDocument,
    started_at: Timestamp,
    resumed_from: Option<Uuid>,
    synced_snapshot: Option<Timestamp>,
    completion: Option<CompletionDocument>,
}

#[derive(Serialize, Deserialize)]
struct CompletionDocument {
    finished_at: Timestamp,
    outcome: OutcomeDocument,
    statistics: StatisticsDocument,
    is_unfinished_snapshot_discarded: bool,
    replaced_local_files: Vec<String>,
}

#[derive(Serialize, Deserialize)]
enum TriggerDocument {
    Manual,
    Schedule,
    UsbDrive,
    Sync,
}

#[derive(Serialize, Deserialize)]
enum OutcomeDocument {
    Success,
    PartialFailure {
        failed_files: Vec<FailedFileDocument>,
    },
    Failed(FailureDocument),
    NothingChanged,
    Stopped,
    Interrupted,
    Skipped(SkipReasonDocument),
}

#[derive(Serialize, Deserialize)]
enum SkipReasonDocument {
    AlreadyRunning,
    NewerBackupFromAnotherComputer,
}

impl SkipReasonDocument {
    fn from_reason(reason: SkipReason) -> Self {
        match reason {
            SkipReason::AlreadyRunning => Self::AlreadyRunning,
            SkipReason::NewerBackupFromAnotherComputer => Self::NewerBackupFromAnotherComputer,
        }
    }

    fn into_reason(self) -> SkipReason {
        match self {
            Self::AlreadyRunning => SkipReason::AlreadyRunning,
            Self::NewerBackupFromAnotherComputer => SkipReason::NewerBackupFromAnotherComputer,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct FailedFileDocument {
    relative_path: String,
    problem: FileProblemDocument,
}

#[derive(Serialize, Deserialize)]
enum FileProblemDocument {
    PermissionDenied,
    NotFound,
    NoSpaceLeft,
    AlreadyExists,
    CannotStore(CannotStoreReasonDocument),
    Other(String),
}

#[derive(Serialize, Deserialize)]
enum CannotStoreReasonDocument {
    ExceedsMaximumFileSize { maximum_file_size_in_bytes: u64 },
    SymbolicLinksNotSupported,
}

#[derive(Serialize, Deserialize)]
enum FailureDocument {
    InsufficientSpace {
        required_bytes: u64,
        available_bytes: u64,
    },
    DestinationUnreachable,
    DeviceRemoved,
    DestinationInsideSource {
        destination: PathBuf,
        source_folder: PathBuf,
    },
    FileSystem {
        path: PathBuf,
        problem: FileProblemDocument,
    },
}

#[derive(Serialize, Deserialize)]
struct StatisticsDocument {
    files_added: u64,
    files_changed: u64,
    files_deleted: u64,
    files_unchanged: u64,
    bytes_copied: u64,
}

impl Document for ExecutionRecordDocument {
    type Aggregate = ExecutionRecord;

    fn from_aggregate(record: &ExecutionRecord) -> Self {
        let completion = match (record.finished_at(), record.outcome(), record.statistics()) {
            (Some(finished_at), Some(outcome), Some(statistics)) => Some(CompletionDocument {
                finished_at,
                outcome: OutcomeDocument::from_outcome(outcome),
                statistics: StatisticsDocument::from_statistics(statistics),
                is_unfinished_snapshot_discarded: record.is_unfinished_snapshot_discarded(),
                replaced_local_files: record
                    .replaced_local_files()
                    .iter()
                    .map(|path| path.as_str().to_string())
                    .collect(),
            }),
            _ => None,
        };
        Self {
            id: record.id().as_uuid(),
            plan_id: record.plan_id().as_uuid(),
            destination: record
                .destination()
                .map(DestinationDocument::from_destination),
            trigger: match record.trigger() {
                RunTrigger::Manual => TriggerDocument::Manual,
                RunTrigger::Schedule => TriggerDocument::Schedule,
                RunTrigger::UsbDrive => TriggerDocument::UsbDrive,
                RunTrigger::Sync => TriggerDocument::Sync,
            },
            started_at: record.started_at(),
            resumed_from: record.resumed_from().map(|id| id.as_uuid()),
            synced_snapshot: record
                .synced_snapshot()
                .map(|snapshot| snapshot.created_at()),
            completion,
        }
    }

    /// Rebuilds the record through its lifecycle, so stored data breaking its rules is rejected.
    fn into_aggregate(self) -> Result<ExecutionRecord, CorruptDocument> {
        let id = ExecutionRecordId::from_uuid(self.id);
        let plan_id = BackupPlanId::from_uuid(self.plan_id);
        let trigger = match self.trigger {
            TriggerDocument::Manual => RunTrigger::Manual,
            TriggerDocument::Schedule => RunTrigger::Schedule,
            TriggerDocument::UsbDrive => RunTrigger::UsbDrive,
            TriggerDocument::Sync => RunTrigger::Sync,
        };
        let Some(destination) = self.destination else {
            // Only skipped runs of a whole plan have no destination.
            return match self.completion.map(|completion| completion.outcome) {
                Some(OutcomeDocument::Skipped(reason)) => Ok(ExecutionRecord::skipped(
                    id,
                    plan_id,
                    trigger,
                    self.started_at,
                    reason.into_reason(),
                )),
                _ => Err("a record without destination must be a skipped run".into()),
            };
        };
        let destination = destination.into_destination()?;
        let mut record = match (trigger, self.synced_snapshot, self.resumed_from) {
            (RunTrigger::Sync, Some(synced_snapshot), None) => ExecutionRecord::start_sync(
                id,
                plan_id,
                destination,
                self.started_at,
                SnapshotId::new(synced_snapshot),
            ),
            (RunTrigger::Sync, _, _) | (_, Some(_), _) => {
                return Err("only a sync brings a snapshot, and it continues no backup".into());
            }
            (trigger, None, resumed_from) => ExecutionRecord::start(
                id,
                plan_id,
                destination,
                trigger,
                self.started_at,
                resumed_from.map(ExecutionRecordId::from_uuid),
            ),
        };
        if let Some(completion) = self.completion {
            let replaced_local_files = completion
                .replaced_local_files
                .iter()
                .map(|path| RelativePath::new(path))
                .collect::<Result<Vec<_>, _>>()?;
            record.finish_sync(
                completion.outcome.into_outcome()?,
                completion.statistics.into_statistics(),
                replaced_local_files,
                completion.finished_at,
            )?;
            if completion.is_unfinished_snapshot_discarded {
                record.discard_unfinished_snapshot();
            }
        }
        Ok(record)
    }
}

impl OutcomeDocument {
    fn from_outcome(outcome: &RunOutcome) -> Self {
        match outcome {
            RunOutcome::Success => Self::Success,
            RunOutcome::PartialFailure { failed_files } => Self::PartialFailure {
                failed_files: failed_files
                    .iter()
                    .map(|failed_file| FailedFileDocument {
                        relative_path: failed_file.relative_path.as_str().to_string(),
                        problem: FileProblemDocument::from_problem(&failed_file.problem),
                    })
                    .collect(),
            },
            RunOutcome::Failed(reason) => Self::Failed(FailureDocument::from_reason(reason)),
            RunOutcome::NothingChanged => Self::NothingChanged,
            RunOutcome::Stopped => Self::Stopped,
            RunOutcome::Interrupted => Self::Interrupted,
            RunOutcome::Skipped(reason) => Self::Skipped(SkipReasonDocument::from_reason(*reason)),
        }
    }

    fn into_outcome(self) -> Result<RunOutcome, CorruptDocument> {
        Ok(match self {
            Self::Success => RunOutcome::Success,
            Self::PartialFailure { failed_files } => RunOutcome::PartialFailure {
                failed_files: failed_files
                    .into_iter()
                    .map(|failed_file| {
                        Ok(FailedFile {
                            relative_path: RelativePath::new(&failed_file.relative_path)?,
                            problem: failed_file.problem.into_problem(),
                        })
                    })
                    .collect::<Result<Vec<_>, CorruptDocument>>()?,
            },
            Self::Failed(reason) => RunOutcome::Failed(reason.into_reason()?),
            Self::NothingChanged => RunOutcome::NothingChanged,
            Self::Stopped => RunOutcome::Stopped,
            Self::Interrupted => RunOutcome::Interrupted,
            Self::Skipped(reason) => RunOutcome::Skipped(reason.into_reason()),
        })
    }
}

impl FileProblemDocument {
    fn from_problem(problem: &FileProblem) -> Self {
        match problem {
            FileProblem::PermissionDenied => Self::PermissionDenied,
            FileProblem::NotFound => Self::NotFound,
            FileProblem::NoSpaceLeft => Self::NoSpaceLeft,
            FileProblem::AlreadyExists => Self::AlreadyExists,
            FileProblem::CannotStore(CannotStoreReason::ExceedsMaximumFileSize {
                maximum_file_size_in_bytes,
            }) => Self::CannotStore(CannotStoreReasonDocument::ExceedsMaximumFileSize {
                maximum_file_size_in_bytes: *maximum_file_size_in_bytes,
            }),
            FileProblem::CannotStore(CannotStoreReason::SymbolicLinksNotSupported) => {
                Self::CannotStore(CannotStoreReasonDocument::SymbolicLinksNotSupported)
            }
            FileProblem::Other(message) => Self::Other(message.clone()),
        }
    }

    fn into_problem(self) -> FileProblem {
        match self {
            Self::PermissionDenied => FileProblem::PermissionDenied,
            Self::NotFound => FileProblem::NotFound,
            Self::NoSpaceLeft => FileProblem::NoSpaceLeft,
            Self::AlreadyExists => FileProblem::AlreadyExists,
            Self::CannotStore(CannotStoreReasonDocument::ExceedsMaximumFileSize {
                maximum_file_size_in_bytes,
            }) => FileProblem::CannotStore(CannotStoreReason::ExceedsMaximumFileSize {
                maximum_file_size_in_bytes,
            }),
            Self::CannotStore(CannotStoreReasonDocument::SymbolicLinksNotSupported) => {
                FileProblem::CannotStore(CannotStoreReason::SymbolicLinksNotSupported)
            }
            Self::Other(message) => FileProblem::Other(message),
        }
    }
}

impl FailureDocument {
    fn from_reason(reason: &FailureReason) -> Self {
        match reason {
            FailureReason::InsufficientSpace(insufficient) => Self::InsufficientSpace {
                required_bytes: insufficient.required_bytes,
                available_bytes: insufficient.available_bytes,
            },
            FailureReason::DestinationUnreachable => Self::DestinationUnreachable,
            FailureReason::DeviceRemoved => Self::DeviceRemoved,
            FailureReason::DestinationInsideSource(inside) => Self::DestinationInsideSource {
                destination: inside.destination.as_path().to_path_buf(),
                source_folder: inside.source_folder.as_path().to_path_buf(),
            },
            FailureReason::FileSystem { path, problem } => Self::FileSystem {
                path: path.clone(),
                problem: FileProblemDocument::from_problem(problem),
            },
        }
    }

    fn into_reason(self) -> Result<FailureReason, CorruptDocument> {
        Ok(match self {
            Self::InsufficientSpace {
                required_bytes,
                available_bytes,
            } => FailureReason::InsufficientSpace(InsufficientSpace {
                required_bytes,
                available_bytes,
            }),
            Self::DestinationUnreachable => FailureReason::DestinationUnreachable,
            Self::DeviceRemoved => FailureReason::DeviceRemoved,
            Self::DestinationInsideSource {
                destination,
                source_folder,
            } => FailureReason::DestinationInsideSource(DestinationInsideSource {
                destination: AbsolutePath::new(destination)?,
                source_folder: AbsolutePath::new(source_folder)?,
            }),
            Self::FileSystem { path, problem } => FailureReason::FileSystem {
                path,
                problem: problem.into_problem(),
            },
        })
    }
}

impl StatisticsDocument {
    fn from_statistics(statistics: RunStatistics) -> Self {
        Self {
            files_added: statistics.change_counts.files_added,
            files_changed: statistics.change_counts.files_changed,
            files_deleted: statistics.change_counts.files_deleted,
            files_unchanged: statistics.change_counts.files_unchanged,
            bytes_copied: statistics.bytes_copied,
        }
    }

    fn into_statistics(self) -> RunStatistics {
        RunStatistics {
            change_counts: ChangeCounts {
                files_added: self.files_added,
                files_changed: self.files_changed,
                files_deleted: self.files_deleted,
                files_unchanged: self.files_unchanged,
            },
            bytes_copied: self.bytes_copied,
        }
    }
}

#[cfg(test)]
mod tests {
    use application::testing::paths::at_second;
    use application::testing::places::folder_destination;
    use test_case::test_case;

    use super::*;

    fn sync_document() -> ExecutionRecordDocument {
        ExecutionRecordDocument::from_aggregate(&ExecutionRecord::start_sync(
            ExecutionRecordId::from_uuid(Uuid::from_u128(1)),
            BackupPlanId::from_uuid(Uuid::from_u128(300)),
            folder_destination("/mnt/nas"),
            at_second(10),
            SnapshotId::new(at_second(5)),
        ))
    }

    #[test_case(ExecutionRecordDocument { trigger: TriggerDocument::Manual, ..sync_document() } ; "a sync started by hand")]
    #[test_case(ExecutionRecordDocument { resumed_from: Some(Uuid::from_u128(9)), ..sync_document() } ; "a sync continuing a backup")]
    #[test_case(ExecutionRecordDocument { synced_snapshot: None, ..sync_document() } ; "a sync without the snapshot it brings")]
    fn should_reject_a_sync_record_that_contradicts_itself(document: ExecutionRecordDocument) {
        assert!(document.into_aggregate().is_err());
    }
}
