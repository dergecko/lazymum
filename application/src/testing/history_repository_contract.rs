//! Behavior every [`HistoryRepository`] implementation must show, shared by fakes and real adapters.

use std::num::NonZeroU32;

use domain::absolute_path::AbsolutePath;
use domain::configuration::destination_group::Destination;
use domain::ids::{BackupPlanId, ExecutionRecordId};
use domain::run::execution_record::{
    ExecutionRecord, RunOutcome, RunStatistics, RunTrigger, SkipReason,
};
use jiff::Timestamp;
use uuid::Uuid;

use crate::ports::history_repository::{HistoryRepository, Page};

/// Runs all contract checks, each on a fresh repository.
pub async fn check_history_repository_contract<R: HistoryRepository>(
    create_repository: impl Fn() -> R,
) {
    should_list_records_of_one_plan_newest_first(&create_repository()).await;
    should_page_through_records(&create_repository()).await;
    should_list_only_unfinished_records(&create_repository()).await;
    should_find_latest_record_of_a_destination(&create_repository()).await;
    should_find_no_latest_record_for_destination_without_runs(&create_repository()).await;
}

fn plan(number: u128) -> BackupPlanId {
    BackupPlanId::from_uuid(Uuid::from_u128(number))
}

fn destination(folder: &str) -> Destination {
    let path = if cfg!(windows) {
        format!("C:{folder}")
    } else {
        folder.to_string()
    };
    Destination::LocalFolder {
        path: AbsolutePath::new(path).unwrap(),
    }
}

fn at_second(second: i64) -> Timestamp {
    Timestamp::from_second(1_774_692_000 + second).unwrap()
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
