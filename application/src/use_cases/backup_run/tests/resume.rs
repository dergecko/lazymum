//! Continuing unfinished snapshots.

use domain::snapshot::snapshot_info::is_snapshot_info_file;

use super::*;
use crate::testing::places::folder_destination;

#[tokio::test]
async fn should_resume_an_unfinished_snapshot_under_its_original_name() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/done.txt", b"already there", 10);
    fixture.add_source_file("/home/anna/missing.txt", b"todo", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let first_attempt = fixture
        .store_earlier_attempt(50, plan, "/mnt/nas", RunOutcome::Stopped)
        .await;
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished(UNFINISHED_NAME),
        "/home/anna/done.txt",
        b"already there",
        10,
    );

    let (records, _) = fixture.run(plan).await;

    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![UNFINISHED_NAME.to_string()]
    );
    for (file, contents) in [
        ("/home/anna/done.txt", b"already there".as_slice()),
        ("/home/anna/missing.txt", b"todo".as_slice()),
    ] {
        assert_eq!(
            fixture
                .ports
                .file_system
                .file_contents(&fixture.snapshot_file("/mnt/nas", plan, UNFINISHED_NAME, file)),
            Some(contents.to_vec())
        );
    }
    assert_eq!(records[0].resumed_from(), Some(first_attempt));
    assert_eq!(records[0].outcome(), Some(&RunOutcome::Success));
    assert_eq!(
        records[0].statistics().unwrap().bytes_copied,
        4,
        "only the missing file was copied by this attempt"
    );
}

#[tokio::test]
async fn should_link_a_resumed_run_to_the_attempt_that_started_the_snapshot() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let first_attempt = fixture
        .store_earlier_attempt(50, plan, "/mnt/nas", RunOutcome::Stopped)
        .await;
    let mut second_attempt = ExecutionRecord::start(
        ExecutionRecordId::from_uuid(Uuid::from_u128(60)),
        plan,
        folder_destination("/mnt/nas"),
        RunTrigger::Manual,
        at_second(60),
        Some(first_attempt),
    );
    second_attempt
        .finish(RunOutcome::Interrupted, Default::default(), at_second(61))
        .unwrap();
    fixture.ports.history.save(&second_attempt).await.unwrap();
    fixture.ports.file_system.add_directory(
        &fixture
            .plan_folder("/mnt/nas", plan)
            .join(&relative_path(&unfinished(UNFINISHED_NAME))),
    );
    fixture.mark_plan_folder("/mnt/nas", plan);

    let (records, _) = fixture.run(plan).await;

    assert_eq!(records[0].resumed_from(), Some(first_attempt));
}

#[tokio::test]
async fn should_remove_entries_that_changed_or_vanished_on_the_source_while_stopped() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/changed.txt", b"new version", 500);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let unfinished_folder = unfinished(UNFINISHED_NAME);
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished_folder,
        "/home/anna/changed.txt",
        b"old",
        10,
    );
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished_folder,
        "/home/anna/deleted.txt",
        b"gone",
        10,
    );
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished_folder,
        "/home/anna/big.iso.lazymum-incomplete",
        b"half",
        10,
    );

    fixture.run(plan).await;

    let walked = fixture
        .ports
        .file_system
        .walk(
            &fixture
                .plan_folder("/mnt/nas", plan)
                .join(&relative_path(UNFINISHED_NAME)),
        )
        .await
        .unwrap();
    let paths: Vec<_> = walked
        .files
        .iter()
        .map(|file| file.relative_path.clone())
        .filter(|path| !is_snapshot_info_file(path))
        .collect();
    assert_eq!(paths, vec![stored_as("/home/anna/changed.txt")]);
    assert_eq!(
        fixture
            .ports
            .file_system
            .file_contents(&fixture.snapshot_file(
                "/mnt/nas",
                plan,
                UNFINISHED_NAME,
                "/home/anna/changed.txt"
            )),
        Some(b"new version".to_vec())
    );
}

#[tokio::test]
async fn should_delete_unfinished_snapshots_older_than_the_latest_finished_one() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        UNFINISHED_NAME,
        "/home/anna/a.txt",
        b"a",
        10,
    );
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished("2026-05-12T08-00-00+0200"),
        "/home/anna/a.txt",
        b"a",
        10,
    );

    let (records, _) = fixture.run(plan).await;

    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![UNFINISHED_NAME.to_string(), FIRST_SNAPSHOT.to_string()]
    );
    assert_eq!(records[0].resumed_from(), None);
}

#[tokio::test]
async fn should_resume_only_the_newest_unfinished_snapshot_and_delete_the_others() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let older = unfinished("2026-05-12T08-00-00+0200");
    fixture.add_snapshot_file("/mnt/nas", plan, &older, "/home/anna/a.txt", b"a", 10);
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished(UNFINISHED_NAME),
        "/home/anna/a.txt",
        b"a",
        10,
    );

    fixture.run(plan).await;

    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![UNFINISHED_NAME.to_string()]
    );
}

#[tokio::test]
async fn should_need_space_only_for_the_rest_when_resuming() {
    let fixture = Fixture::new();
    let margin = 10 * 1024 * 1024;
    fixture.add_source_file("/home/anna/big.bin", &[1; 1000], 10);
    fixture.add_source_file("/home/anna/small.bin", &[2; 100], 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished(UNFINISHED_NAME),
        "/home/anna/big.bin",
        &[1; 1000],
        10,
    );
    fixture
        .ports
        .file_system
        .set_free_space_in_bytes(margin + 100);

    let (records, _) = fixture.run(plan).await;

    assert_eq!(records[0].outcome(), Some(&RunOutcome::Success));
}

#[tokio::test]
async fn should_keep_the_unfinished_snapshot_when_even_the_rest_does_not_fit() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/done.txt", b"done", 10);
    fixture.add_source_file("/home/anna/movie.mkv", &[0; 100], 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished(UNFINISHED_NAME),
        "/home/anna/done.txt",
        b"done",
        10,
    );
    fixture.ports.file_system.set_free_space_in_bytes(50);

    let (records, _) = fixture.run(plan).await;

    assert!(matches!(
        records[0].outcome(),
        Some(RunOutcome::Failed(FailureReason::InsufficientSpace(_)))
    ));
    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![unfinished(UNFINISHED_NAME)]
    );
    assert_eq!(
        fixture
            .ports
            .file_system
            .file_contents(&fixture.snapshot_file(
                "/mnt/nas",
                plan,
                &unfinished(UNFINISHED_NAME),
                "/home/anna/done.txt"
            )),
        Some(b"done".to_vec())
    );
}

#[tokio::test]
async fn should_continue_progress_from_the_work_already_done() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.bin", &[1; 300], 10);
    fixture.add_source_file("/home/anna/b.bin", &[2; 100], 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished(UNFINISHED_NAME),
        "/home/anna/a.bin",
        &[1; 300],
        10,
    );

    let (_, progress) = fixture.run(plan).await;

    let first = &progress.first().unwrap().progress;
    assert!(
        first.bytes_copied > 300,
        "the first update already includes the 300 bytes done before, got {first:?}"
    );
    let last = &progress.last().unwrap().progress;
    assert_eq!((last.files_completed, last.total_files), (2, 2));
    assert_eq!((last.bytes_copied, last.total_bytes), (400, 400));
}

#[tokio::test]
async fn should_announce_that_a_destination_is_resumed() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished(UNFINISHED_NAME),
        "/home/anna/a.txt",
        b"a",
        10,
    );

    let (_, events) = fixture
        .run_collecting_events(plan, CancellationToken::new())
        .await;

    assert!(matches!(
        events.first(),
        Some(RunEvent::DestinationStarted {
            is_resumed: true,
            ..
        })
    ));
}

#[tokio::test]
async fn should_leave_a_snapshot_another_computer_is_writing_alone() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let other = format!("{UNFINISHED_NAME}.partial-00000000-0000-0000-0000-000000000901");
    fixture.add_snapshot_file("/mnt/nas", plan, &other, "/home/anna/a.txt", b"a", 10);

    let (records, _) = fixture.run(plan).await;

    assert_eq!(records[0].resumed_from(), None);
    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![other, FIRST_SNAPSHOT.to_string()]
    );
}
