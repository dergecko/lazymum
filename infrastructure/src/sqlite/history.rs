//! The history repository, querying the columns kept next to each record's document.

use std::future::Future;

use application::ports::history_repository::{HistoryRepository, Page};
use application::ports::repository::{Repository, RepositoryError};
use domain::configuration::destinations::Destination;
use domain::ids::{BackupPlanId, ExecutionRecordId};
use domain::run::execution_record::ExecutionRecord;
use jiff::Timestamp;

use super::documents::{Document, ExecutionRecordDocument, destination_key};
use super::repositories::read_document;
use super::{IntoRepositoryError, SqliteDatabase};

/// The columns a record is queried by, next to its document.
struct RecordRow {
    id: String,
    plan_id: String,
    destination: Option<String>,
    started_at: i64,
    finished_at: Option<i64>,
    document: String,
}

impl RecordRow {
    fn from_record(record: &ExecutionRecord) -> Result<Self, RepositoryError> {
        Ok(Self {
            id: record.id().to_string(),
            plan_id: record.plan_id().to_string(),
            destination: record
                .destination()
                .map(destination_key)
                .transpose()
                .map_err(IntoRepositoryError::into_repository_error)?,
            started_at: nanoseconds(record.started_at())?,
            finished_at: record.finished_at().map(nanoseconds).transpose()?,
            document: serde_json::to_string(&ExecutionRecordDocument::from_aggregate(record))
                .map_err(IntoRepositoryError::into_repository_error)?,
        })
    }
}

/// Nanoseconds since the Unix epoch, which fit the column until the year 2262.
fn nanoseconds(timestamp: Timestamp) -> Result<i64, RepositoryError> {
    i64::try_from(timestamp.as_nanosecond())
        .map_err(|_| RepositoryError::Corrupt(format!("{timestamp} can't be stored")))
}

fn read_records(documents: &[String]) -> Result<Vec<ExecutionRecord>, RepositoryError> {
    documents
        .iter()
        .map(|document| read_document::<ExecutionRecordDocument>(document))
        .collect()
}

impl Repository<ExecutionRecord> for SqliteDatabase {
    fn save(
        &self,
        record: &ExecutionRecord,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send {
        let row = RecordRow::from_record(record);
        async move {
            let row = row?;
            sqlx::query!(
                "INSERT INTO execution_records (id, plan_id, destination, started_at, finished_at, document)
                 VALUES (?, ?, ?, ?, ?, ?)
                 ON CONFLICT (id) DO UPDATE SET
                     plan_id = excluded.plan_id,
                     destination = excluded.destination,
                     started_at = excluded.started_at,
                     finished_at = excluded.finished_at,
                     document = excluded.document",
                row.id,
                row.plan_id,
                row.destination,
                row.started_at,
                row.finished_at,
                row.document,
            )
            .execute(&self.pool)
            .await
            .map_err(IntoRepositoryError::into_repository_error)?;
            Ok(())
        }
    }

    fn find(
        &self,
        id: ExecutionRecordId,
    ) -> impl Future<Output = Result<Option<ExecutionRecord>, RepositoryError>> + Send {
        let id = id.to_string();
        async move {
            let document =
                sqlx::query_scalar!("SELECT document FROM execution_records WHERE id = ?", id)
                    .fetch_optional(&self.pool)
                    .await
                    .map_err(IntoRepositoryError::into_repository_error)?;
            document
                .map(|document| read_document::<ExecutionRecordDocument>(&document))
                .transpose()
        }
    }

    async fn list(&self) -> Result<Vec<ExecutionRecord>, RepositoryError> {
        let documents = sqlx::query_scalar!("SELECT document FROM execution_records")
            .fetch_all(&self.pool)
            .await
            .map_err(IntoRepositoryError::into_repository_error)?;
        read_records(&documents)
    }

    fn delete(
        &self,
        id: ExecutionRecordId,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send {
        let id = id.to_string();
        async move {
            sqlx::query!("DELETE FROM execution_records WHERE id = ?", id)
                .execute(&self.pool)
                .await
                .map_err(IntoRepositoryError::into_repository_error)?;
            Ok(())
        }
    }
}

impl HistoryRepository for SqliteDatabase {
    fn list_for_plan(
        &self,
        plan_id: BackupPlanId,
        page: Page,
    ) -> impl Future<Output = Result<Vec<ExecutionRecord>, RepositoryError>> + Send {
        let plan_id = plan_id.to_string();
        let page_size = i64::from(page.size.get());
        let skipped = i64::from(page.number).saturating_mul(page_size);
        async move {
            let documents = sqlx::query_scalar!(
                "SELECT document FROM execution_records
                 WHERE plan_id = ?
                 ORDER BY started_at DESC, id DESC
                 LIMIT ? OFFSET ?",
                plan_id,
                page_size,
                skipped,
            )
            .fetch_all(&self.pool)
            .await
            .map_err(IntoRepositoryError::into_repository_error)?;
            read_records(&documents)
        }
    }

    async fn unfinished_records(&self) -> Result<Vec<ExecutionRecord>, RepositoryError> {
        let documents =
            sqlx::query_scalar!("SELECT document FROM execution_records WHERE finished_at IS NULL")
                .fetch_all(&self.pool)
                .await
                .map_err(IntoRepositoryError::into_repository_error)?;
        read_records(&documents)
    }

    fn latest_for_destination(
        &self,
        plan_id: BackupPlanId,
        destination: &Destination,
    ) -> impl Future<Output = Result<Option<ExecutionRecord>, RepositoryError>> + Send {
        let plan_id = plan_id.to_string();
        let destination = destination_key(destination);
        async move {
            let destination = destination.map_err(IntoRepositoryError::into_repository_error)?;
            let document = sqlx::query_scalar!(
                "SELECT document FROM execution_records
                 WHERE plan_id = ? AND destination = ?
                 ORDER BY started_at DESC, id DESC
                 LIMIT 1",
                plan_id,
                destination,
            )
            .fetch_optional(&self.pool)
            .await
            .map_err(IntoRepositoryError::into_repository_error)?;
            document
                .map(|document| read_document::<ExecutionRecordDocument>(&document))
                .transpose()
        }
    }
}

#[cfg(test)]
mod tests {
    use application::testing::history_repository_contract::check_history_repository_contract;
    use application::testing::paths::{absolute_path, at_second};
    use application::testing::repository_contract::check_repository_contract;
    use domain::relative_path::RelativePath;
    use domain::run::execution_record::{
        FailedFile, FailureReason, FileProblem, RunOutcome, RunStatistics, RunTrigger, SkipReason,
    };
    use domain::snapshot::change_plan::{CannotStoreReason, ChangeCounts};
    use domain::snapshot::snapshot_id::SnapshotId;
    use uuid::Uuid;

    use super::*;
    use application::testing::places::folder_destination;

    async fn database() -> SqliteDatabase {
        SqliteDatabase::in_memory().await.unwrap()
    }

    fn record(id: u128, outcome: RunOutcome) -> ExecutionRecord {
        let mut record = ExecutionRecord::start(
            ExecutionRecordId::from_uuid(Uuid::from_u128(id)),
            BackupPlanId::from_uuid(Uuid::from_u128(300)),
            folder_destination("/mnt/nas"),
            RunTrigger::UsbDrive,
            at_second(0),
            Some(ExecutionRecordId::from_uuid(Uuid::from_u128(99))),
        );
        let statistics = RunStatistics {
            change_counts: ChangeCounts {
                files_added: 1,
                files_changed: 2,
                files_deleted: 3,
                files_unchanged: 4,
            },
            bytes_copied: 500,
        };
        record.finish(outcome, statistics, at_second(60)).unwrap();
        record
    }

    #[tokio::test]
    async fn should_satisfy_the_history_repository_contract() {
        check_history_repository_contract(database).await;
    }

    #[tokio::test]
    async fn should_store_every_kind_of_outcome() {
        let partial_failure = RunOutcome::PartialFailure {
            failed_files: vec![
                FailedFile {
                    relative_path: RelativePath::new("home/anna/mail.pst").unwrap(),
                    problem: FileProblem::PermissionDenied,
                },
                FailedFile {
                    relative_path: RelativePath::new("home/anna/movie.mkv").unwrap(),
                    problem: FileProblem::CannotStore(CannotStoreReason::ExceedsMaximumFileSize {
                        maximum_file_size_in_bytes: 4_294_967_295,
                    }),
                },
            ],
        };
        let file_system_failure = RunOutcome::Failed(FailureReason::FileSystem {
            path: absolute_path("/mnt/nas").as_path().to_path_buf(),
            problem: FileProblem::Other("device busy".to_string()),
        });
        check_repository_contract(
            database,
            record(1, partial_failure),
            record(2, file_system_failure),
            record(1, RunOutcome::Interrupted),
        )
        .await;
    }

    #[tokio::test]
    async fn should_store_the_files_a_sync_replaced() {
        let database = database().await;
        let mut sync = ExecutionRecord::start_sync(
            ExecutionRecordId::from_uuid(Uuid::from_u128(1)),
            BackupPlanId::from_uuid(Uuid::from_u128(300)),
            folder_destination("/mnt/nas"),
            at_second(10),
            SnapshotId::new(at_second(5)),
        );
        sync.finish_sync(
            RunOutcome::Success,
            RunStatistics::default(),
            vec![RelativePath::new("anna/notes.txt").unwrap()],
            at_second(20),
        )
        .unwrap();

        database.save(&sync).await.unwrap();

        let found = Repository::<ExecutionRecord>::find(&database, sync.id()).await;
        assert_eq!(found, Ok(Some(sync)));
    }

    #[tokio::test]
    async fn should_store_a_run_that_found_nothing_changed() {
        let database = database().await;
        let unchanged = record(1, RunOutcome::NothingChanged);

        database.save(&unchanged).await.unwrap();

        let found = Repository::<ExecutionRecord>::find(&database, unchanged.id()).await;
        assert_eq!(found, Ok(Some(unchanged)));
    }

    #[tokio::test]
    async fn should_store_skipped_runs_without_destination() {
        let database = database().await;
        let skipped = ExecutionRecord::skipped(
            ExecutionRecordId::from_uuid(Uuid::from_u128(1)),
            BackupPlanId::from_uuid(Uuid::from_u128(300)),
            RunTrigger::Schedule,
            at_second(10),
            SkipReason::AlreadyRunning,
        );

        database.save(&skipped).await.unwrap();

        let found = Repository::<ExecutionRecord>::find(&database, skipped.id()).await;
        assert_eq!(found, Ok(Some(skipped)));
    }
}
