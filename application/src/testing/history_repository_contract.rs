//! Behavior every [`HistoryRepository`] implementation must show, shared by fakes and real adapters.

use std::num::NonZeroU32;

use domain::configuration::destinations::Destination;
use domain::ids::{BackupPlanId, ExecutionRecordId};
use domain::relative_path::RelativePath;
use domain::run::execution_record::{
    ExecutionRecord, RunOutcome, RunStatistics, RunTrigger, SkipReason,
};
use domain::snapshot::snapshot_id::SnapshotId;
use uuid::Uuid;

use crate::ports::history_repository::{HistoryRepository, Page};
use crate::testing::paths::at_second;
use crate::testing::places::folder_destination;

/// Runs all contract checks, each on a fresh repository.
pub async fn check_history_repository_contract<R: HistoryRepository>(
    create_repository: impl AsyncFn() -> R,
) {
    should_list_records_of_one_plan_newest_first(&create_repository().await).await;
    should_page_through_records(&create_repository().await).await;
    should_list_only_unfinished_records(&create_repository().await).await;
    should_find_latest_record_of_a_destination(&create_repository().await).await;
    should_find_no_latest_record_for_destination_without_runs(&create_repository().await).await;
    should_tell_destinations_in_one_place_apart_by_their_folder(&create_repository().await).await;
    should_keep_a_started_over_record_started_over(&create_repository().await).await;
    should_keep_the_snapshot_a_sync_brought(&create_repository().await).await;
}

async fn should_keep_the_snapshot_a_sync_brought<R: HistoryRepository>(repository: &R) {
    let mut synced = ExecutionRecord::start_sync(
        ExecutionRecordId::from_uuid(Uuid::from_u128(1)),
        plan(1),
        destination("/mnt/nas"),
        at_second(10),
        SnapshotId::new(at_second(5)),
    );
    synced
        .finish(RunOutcome::Success, RunStatistics::default(), at_second(20))
        .unwrap();

    repository.save(&synced).await.unwrap();

    assert_eq!(repository.find(synced.id()).await.unwrap(), Some(synced));
}

async fn should_keep_a_started_over_record_started_over<R: HistoryRepository>(repository: &R) {
    let mut stopped = running(1, 1, "/mnt/nas", 0);
    stopped
        .finish(RunOutcome::Stopped, RunStatistics::default(), at_second(10))
        .unwrap();
    stopped.discard_unfinished_snapshot();

    repository.save(&stopped).await.unwrap();

    let stored = repository.find(stopped.id()).await.unwrap().unwrap();
    assert!(stored.is_unfinished_snapshot_discarded());
    assert_eq!(stored, stopped);
}

async fn should_tell_destinations_in_one_place_apart_by_their_folder<R: HistoryRepository>(
    repository: &R,
) {
    let place_itself = destination("/mnt/nas");
    let folder_inside = Destination {
        subfolder: Some(RelativePath::new("anna").unwrap()),
        ..place_itself.clone()
    };
    let in_folder = ExecutionRecord::start(
        ExecutionRecordId::from_uuid(Uuid::from_u128(2)),
        plan(1),
        folder_inside.clone(),
        RunTrigger::Manual,
        at_second(200),
        None,
    );
    save_all(repository, &[finished(1, 1, "/mnt/nas", 100), in_folder]).await;

    let latest = |destination: Destination| async move {
        repository
            .latest_for_destination(plan(1), &destination)
            .await
            .unwrap()
            .map(|record| record.id())
    };

    assert_eq!(latest(place_itself).await, Some(record_ids(&[1])[0]));
    assert_eq!(latest(folder_inside).await, Some(record_ids(&[2])[0]));
}

fn plan(number: u128) -> BackupPlanId {
    BackupPlanId::from_uuid(Uuid::from_u128(number))
}

fn destination(folder: &str) -> Destination {
    folder_destination(folder)
}

fn running(id: u128, plan_number: u128, folder: &str, started_second: i64) -> ExecutionRecord {
    ExecutionRecord::start(
        ExecutionRecordId::from_uuid(Uuid::from_u128(id)),
        plan(plan_number),
        destination(folder),
        RunTrigger::Manual,
        at_second(started_second),
        None,
    )
}

fn finished(id: u128, plan_number: u128, folder: &str, started_second: i64) -> ExecutionRecord {
    let mut record = running(id, plan_number, folder, started_second);
    record
        .finish(
            RunOutcome::Success,
            RunStatistics::default(),
            at_second(started_second + 10),
        )
        .unwrap();
    record
}

fn ids(records: &[ExecutionRecord]) -> Vec<ExecutionRecordId> {
    records.iter().map(ExecutionRecord::id).collect()
}

fn record_ids(numbers: &[u128]) -> Vec<ExecutionRecordId> {
    numbers
        .iter()
        .map(|number| ExecutionRecordId::from_uuid(Uuid::from_u128(*number)))
        .collect()
}

fn page(number: u32, size: u32) -> Page {
    Page {
        number,
        size: NonZeroU32::new(size).unwrap(),
    }
}

async fn save_all<R: HistoryRepository>(repository: &R, records: &[ExecutionRecord]) {
    for record in records {
        repository.save(record).await.unwrap();
    }
}

async fn should_list_records_of_one_plan_newest_first<R: HistoryRepository>(repository: &R) {
    save_all(
        repository,
        &[
            finished(1, 1, "/mnt/nas", 100),
            finished(2, 2, "/mnt/nas", 200),
            finished(3, 1, "/mnt/nas", 300),
            ExecutionRecord::skipped(
                ExecutionRecordId::from_uuid(Uuid::from_u128(4)),
                plan(1),
                RunTrigger::Schedule,
                at_second(200),
                SkipReason::AlreadyRunning,
            ),
        ],
    )
    .await;

    let records = repository
        .list_for_plan(plan(1), page(0, 10))
        .await
        .unwrap();

    assert_eq!(
        ids(&records),
        record_ids(&[3, 4, 1]),
        "records of plan 1, newest first"
    );
}

async fn should_page_through_records<R: HistoryRepository>(repository: &R) {
    save_all(
        repository,
        &[
            finished(1, 1, "/mnt/nas", 100),
            finished(2, 1, "/mnt/nas", 200),
            finished(3, 1, "/mnt/nas", 300),
        ],
    )
    .await;

    let first_page = repository.list_for_plan(plan(1), page(0, 2)).await.unwrap();
    let second_page = repository.list_for_plan(plan(1), page(1, 2)).await.unwrap();
    let third_page = repository.list_for_plan(plan(1), page(2, 2)).await.unwrap();

    assert_eq!(ids(&first_page), record_ids(&[3, 2]), "first page");
    assert_eq!(ids(&second_page), record_ids(&[1]), "second page");
    assert_eq!(ids(&third_page), Vec::new(), "page past the end");
}

async fn should_list_only_unfinished_records<R: HistoryRepository>(repository: &R) {
    save_all(
        repository,
        &[
            finished(1, 1, "/mnt/nas", 100),
            running(2, 1, "/mnt/nas", 200),
            running(3, 2, "/media/usb", 300),
        ],
    )
    .await;

    let mut unfinished = ids(&repository.unfinished_records().await.unwrap());
    unfinished.sort();

    assert_eq!(
        unfinished,
        record_ids(&[2, 3]),
        "only records without a finish time"
    );
}

async fn should_find_latest_record_of_a_destination<R: HistoryRepository>(repository: &R) {
    save_all(
        repository,
        &[
            finished(1, 1, "/mnt/nas", 100),
            running(2, 1, "/mnt/nas", 300),
            finished(3, 1, "/media/usb", 400),
            finished(4, 2, "/mnt/nas", 500),
        ],
    )
    .await;

    let latest = repository
        .latest_for_destination(plan(1), &destination("/mnt/nas"))
        .await
        .unwrap();

    assert_eq!(
        latest.map(|record| record.id()),
        Some(ExecutionRecordId::from_uuid(Uuid::from_u128(2))),
        "newest record of plan 1 on /mnt/nas, ignoring other destinations and plans"
    );
}

async fn should_find_no_latest_record_for_destination_without_runs<R: HistoryRepository>(
    repository: &R,
) {
    save_all(repository, &[finished(1, 1, "/mnt/nas", 100)]).await;

    let latest = repository
        .latest_for_destination(plan(1), &destination("/media/usb"))
        .await
        .unwrap();

    assert_eq!(latest, None);
}
