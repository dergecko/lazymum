//! Writing, linking, pruning and reporting snapshots.

use crate::ports::backup_metadata::BackupMetadata;
use domain::configuration::sources::SourceName;

use test_case::test_case;

use super::*;
use crate::ports::this_computer::ComputerIdRepository;
use crate::testing::places::folder_destination;

#[tokio::test]
async fn should_keep_sources_whose_folders_share_a_name_apart() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/notes.txt", b"new", 10);
    fixture.add_source_file("/mnt/old/anna/notes.txt", b"old", 10);
    let plan = fixture
        .store_plan(&["/home/anna", "/mnt/old/anna"], &["/mnt/nas"], 3)
        .await;

    fixture.run(plan).await;

    let snapshot = fixture
        .plan_folder("/mnt/nas", plan)
        .join(&relative_path(FIRST_SNAPSHOT));
    let contents = |path: &str| {
        fixture
            .ports
            .file_system
            .file_contents(&snapshot.join(&relative_path(path)))
    };
    assert_eq!(contents("anna/notes.txt"), Some(b"new".to_vec()));
    assert_eq!(contents("anna 2/notes.txt"), Some(b"old".to_vec()));
}

#[tokio::test]
async fn should_copy_source_files_into_a_new_snapshot_below_the_source_name() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/photos/beach.jpg", b"sand", 10);
    fixture.add_source_file("/home/anna/notes.txt", b"todo", 20);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;

    fixture.run(plan).await;

    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![FIRST_SNAPSHOT.to_string()],
        "one finished snapshot and no unfinished folder left"
    );
    assert_eq!(
        fixture
            .ports
            .file_system
            .file_contents(&fixture.snapshot_file(
                "/mnt/nas",
                plan,
                FIRST_SNAPSHOT,
                "/home/anna/photos/beach.jpg"
            )),
        Some(b"sand".to_vec())
    );
    assert_eq!(
        fixture
            .ports
            .file_system
            .file_contents(&fixture.snapshot_file(
                "/mnt/nas",
                plan,
                FIRST_SNAPSHOT,
                "/home/anna/notes.txt"
            )),
        Some(b"todo".to_vec())
    );
}

#[tokio::test]
async fn should_record_a_successful_run_with_its_statistics() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"aaa", 10);
    fixture.add_source_file("/home/anna/b.txt", b"bb", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;

    let (records, _) = fixture.run(plan).await;

    assert_eq!(records.len(), 1);
    let record = &records[0];
    assert_eq!(record.outcome(), Some(&RunOutcome::Success));
    assert_eq!(record.trigger(), RunTrigger::Manual);
    let statistics = record.statistics().unwrap();
    assert_eq!(statistics.change_counts.files_added, 2);
    assert_eq!(statistics.bytes_copied, 5);
    assert_eq!(
        fixture
            .ports
            .history
            .find(record.id())
            .await
            .unwrap()
            .as_ref(),
        Some(record),
        "the finished record is stored"
    );
}

#[tokio::test]
async fn should_describe_the_computer_and_the_sources_in_the_snapshot() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;

    fixture.run(plan).await;

    let info = fixture
        .ports
        .file_system
        .read_snapshot_info(
            &fixture
                .plan_folder("/mnt/nas", plan)
                .join(&relative_path(FIRST_SNAPSHOT)),
        )
        .await
        .unwrap();
    assert_eq!(info.computer.name.as_str(), "laptop");
    assert_eq!(
        Some(info.computer.id),
        fixture.ports.computer_ids.load().await.unwrap()
    );
    assert_eq!(info.source_names, [SourceName::new("anna").unwrap()]);
}

#[tokio::test]
async fn should_not_count_the_snapshot_info_as_a_backed_up_file() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"aaa", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.run(plan).await;
    fixture.ports.clock.advance(SignedDuration::from_hours(24));

    let (records, _) = fixture.run(plan).await;

    let change_counts = records[0].statistics().unwrap().change_counts;
    assert_eq!(change_counts.files_deleted, 0);
    assert_eq!(change_counts.files_unchanged, 1);
}

#[tokio::test]
async fn should_hard_link_unchanged_files_from_the_previous_snapshot() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"aaa", 10);
    fixture.add_source_file("/home/anna/b.txt", b"b", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.run(plan).await;
    fixture.ports.clock.advance(SignedDuration::from_hours(24));
    fixture
        .ports
        .file_system
        .remove_file(&absolute_path("/home/anna/b.txt"))
        .await
        .unwrap();

    let (records, _) = fixture.run(plan).await;

    let second_snapshot = "2026-05-13T10-00-00+0200";
    assert!(fixture.ports.file_system.are_hard_linked(
        &fixture.snapshot_file("/mnt/nas", plan, FIRST_SNAPSHOT, "/home/anna/a.txt"),
        &fixture.snapshot_file("/mnt/nas", plan, second_snapshot, "/home/anna/a.txt"),
    ));
    let statistics = records[0].statistics().unwrap();
    assert_eq!(statistics.change_counts.files_unchanged, 1);
    assert_eq!(statistics.bytes_copied, 0);
}

#[tokio::test]
async fn should_copy_changed_files_and_leave_out_deleted_ones() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/changed.txt", b"old", 10);
    fixture.add_source_file("/home/anna/deleted.txt", b"gone", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.run(plan).await;
    fixture.add_source_file("/home/anna/changed.txt", b"new!", 500);
    fixture
        .ports
        .file_system
        .remove_file(&absolute_path("/home/anna/deleted.txt"))
        .await
        .unwrap();
    fixture.ports.clock.advance(SignedDuration::from_hours(24));

    let (records, _) = fixture.run(plan).await;

    let second_snapshot = "2026-05-13T10-00-00+0200";
    assert_eq!(
        fixture
            .ports
            .file_system
            .file_contents(&fixture.snapshot_file(
                "/mnt/nas",
                plan,
                second_snapshot,
                "/home/anna/changed.txt"
            )),
        Some(b"new!".to_vec())
    );
    assert_eq!(
        fixture
            .ports
            .file_system
            .file_contents(&fixture.snapshot_file(
                "/mnt/nas",
                plan,
                second_snapshot,
                "/home/anna/deleted.txt"
            )),
        None
    );
    let counts = records[0].statistics().unwrap().change_counts;
    assert_eq!((counts.files_changed, counts.files_deleted), (1, 1));
}

#[tokio::test]
async fn should_prune_snapshots_beyond_the_versions_to_keep() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 2).await;

    for day in 0..3 {
        fixture.add_source_file("/home/anna/a.txt", b"a", 10 + day * 60);
        fixture.run(plan).await;
        fixture.ports.clock.advance(SignedDuration::from_hours(24));
    }

    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![
            "2026-05-13T10-00-00+0200".to_string(),
            "2026-05-14T10-00-00+0200".to_string(),
        ]
    );
}

#[tokio::test]
async fn should_not_write_anything_when_the_destination_lacks_space() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/movie.mkv", &[0; 100], 10);
    fixture.ports.file_system.set_free_space_in_bytes(50);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;

    let (records, _) = fixture.run(plan).await;

    assert!(matches!(
        records[0].outcome(),
        Some(RunOutcome::Failed(FailureReason::InsufficientSpace(insufficient)))
            if insufficient.available_bytes == 50
    ));
    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        Vec::<String>::new(),
        "no snapshot folder was created"
    );
}

#[tokio::test]
async fn should_back_up_the_rest_and_report_unreadable_files() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/ok.txt", b"ok", 10);
    fixture.add_source_file("/home/anna/mail.pst", b"locked", 10);
    fixture
        .ports
        .file_system
        .make_unreadable(&absolute_path("/home/anna/mail.pst"));
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;

    let (records, _) = fixture.run(plan).await;

    assert_eq!(
        records[0].outcome(),
        Some(&RunOutcome::PartialFailure {
            failed_files: vec![FailedFile {
                relative_path: stored_as("/home/anna/mail.pst"),
                problem: FileProblem::PermissionDenied,
            }]
        })
    );
    assert_eq!(
        fixture
            .ports
            .file_system
            .file_contents(&fixture.snapshot_file(
                "/mnt/nas",
                plan,
                FIRST_SNAPSHOT,
                "/home/anna/ok.txt"
            )),
        Some(b"ok".to_vec())
    );
}

#[tokio::test]
async fn should_report_progress_until_everything_is_copied() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/big.bin", &[1; 10_000], 10);
    fixture.add_source_file("/home/anna/small.bin", &[2; 100], 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;

    let (_, progress) = fixture.run(plan).await;

    assert!(
        progress.len() > 2,
        "progress is reported during copying, not only per file"
    );
    let last = progress.last().unwrap();
    assert_eq!(last.plan_id, plan);
    assert_eq!(last.progress.bytes_copied, 10_100);
    assert_eq!(last.progress.files_completed, 2);
    assert_eq!(last.progress.percent_complete, 100.0);
}

#[tokio::test]
async fn should_back_up_to_every_destination_of_the_plan() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture
        .store_plan(&["/home/anna"], &["/mnt/nas", "/mnt/usb"], 3)
        .await;

    let (records, _) = fixture.run(plan).await;

    assert_eq!(records.len(), 2);
    for destination in ["/mnt/nas", "/mnt/usb"] {
        assert_eq!(
            fixture.snapshot_names(destination, plan).await,
            vec![FIRST_SNAPSHOT.to_string()],
            "snapshot on {destination}"
        );
    }
}

#[tokio::test]
async fn should_record_an_unreachable_destination_and_continue_with_the_others() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture
        .store_plan(&["/home/anna"], &["/mnt/missing", "/mnt/nas"], 3)
        .await;

    let (records, _) = fixture.run(plan).await;

    assert_eq!(
        records[0].outcome(),
        Some(&RunOutcome::Failed(FailureReason::DestinationUnreachable))
    );
    assert_eq!(records[1].outcome(), Some(&RunOutcome::Success));
}

#[tokio::test]
async fn should_refuse_to_run_an_unknown_plan() {
    let fixture = Fixture::new();

    let result = fixture
        .backup_run
        .run(
            BackupPlanId::from_uuid(Uuid::from_u128(999)),
            RunTrigger::Manual,
            RunScope::AllDestinations,
            mpsc::unbounded_channel().0,
            CancellationToken::new(),
        )
        .await;

    assert_eq!(result, Err(BackupRunError::NotFound(EntityKind::Plan)));
}

/// A short label per event, ignoring progress, to check the order of milestones.
fn milestones(events: &[RunEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match event {
            RunEvent::DestinationStarted {
                destination,
                is_resumed,
                ..
            } => Some(format!("started {destination:?} resumed={is_resumed}")),
            RunEvent::DestinationFinished(record) => Some(format!(
                "finished {:?} {:?}",
                record.destination(),
                record.outcome()
            )),
            RunEvent::Skipped(record) => Some(format!("skipped {:?}", record.outcome())),
            RunEvent::Progress(_) => None,
        })
        .collect()
}

#[tokio::test]
async fn should_announce_each_destination_before_writing_and_report_its_record_after() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture
        .store_plan(&["/home/anna"], &["/mnt/nas", "/mnt/usb"], 3)
        .await;

    let (records, events) = fixture
        .run_collecting_events(plan, CancellationToken::new())
        .await;

    let nas = folder_destination("/mnt/nas");
    let usb = folder_destination("/mnt/usb");
    assert_eq!(
        milestones(&events),
        vec![
            format!("started {nas:?} resumed=false"),
            format!("finished {:?} {:?}", Some(&nas), Some(&RunOutcome::Success)),
            format!("started {usb:?} resumed=false"),
            format!("finished {:?} {:?}", Some(&usb), Some(&RunOutcome::Success)),
        ]
    );
    assert_eq!(
        events.last(),
        Some(&RunEvent::DestinationFinished(records[1].clone()))
    );
}

#[tokio::test]
async fn should_name_a_second_snapshot_taken_in_the_same_second_one_second_later() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.run(plan).await;
    fixture.add_source_file("/home/anna/b.txt", b"b", 20);

    let (records, _) = fixture.run(plan).await;

    assert_eq!(records[0].outcome(), Some(&RunOutcome::Success));
    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![
            FIRST_SNAPSHOT.to_string(),
            "2026-05-12T10-00-01+0200".to_string()
        ]
    );
}

#[test_case(b"a", 0 ; "the same contents")]
#[test_case(b"b", 1 ; "other contents of the same size and time")]
#[tokio::test]
async fn should_link_a_moved_file_only_when_its_contents_stayed_the_same(
    moved_contents: &[u8],
    expected_bytes_copied: u64,
) {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/old/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.run(plan).await;
    fixture
        .ports
        .file_system
        .remove_file(&absolute_path("/home/anna/old/a.txt"))
        .await
        .unwrap();
    fixture.add_source_file("/home/anna/new/a.txt", moved_contents, 10);
    fixture.ports.clock.advance(SignedDuration::from_hours(24));

    let (records, _) = fixture.run(plan).await;

    let statistics = records[0].statistics().unwrap();
    assert_eq!(statistics.bytes_copied, expected_bytes_copied);
    let is_linked = fixture.ports.file_system.are_hard_linked(
        &fixture.snapshot_file("/mnt/nas", plan, FIRST_SNAPSHOT, "/home/anna/old/a.txt"),
        &fixture.snapshot_file(
            "/mnt/nas",
            plan,
            "2026-05-13T10-00-00+0200",
            "/home/anna/new/a.txt",
        ),
    );
    assert_eq!(is_linked, expected_bytes_copied == 0);
}

#[tokio::test]
async fn should_write_no_snapshot_when_nothing_changed() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.run(plan).await;
    fixture.ports.clock.advance(SignedDuration::from_hours(24));

    let (records, _) = fixture.run(plan).await;

    assert_eq!(records[0].outcome(), Some(&RunOutcome::NothingChanged));
    let statistics = records[0].statistics().unwrap();
    assert_eq!(statistics.change_counts.files_unchanged, 1);
    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![FIRST_SNAPSHOT]
    );
}

#[tokio::test]
async fn should_write_a_snapshot_when_a_source_was_added() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.run(plan).await;
    fixture.ports.clock.advance(SignedDuration::from_hours(24));
    fixture
        .ports
        .file_system
        .add_directory(&absolute_path("/home/bob"));
    let mut stored = fixture.ports.plans.find(plan).await.unwrap().unwrap();
    let folders = vec![absolute_path("/home/anna"), absolute_path("/home/bob")];
    stored.change_sources(stored.sources().with_folders(folders).unwrap());
    fixture.ports.plans.save(&stored).await.unwrap();

    let (records, _) = fixture.run(plan).await;

    assert_eq!(records[0].outcome(), Some(&RunOutcome::Success));
    assert_eq!(fixture.snapshot_names("/mnt/nas", plan).await.len(), 2);
}

#[tokio::test]
async fn should_report_an_unreadable_file_instead_of_saying_nothing_changed() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.run(plan).await;
    fixture.ports.clock.advance(SignedDuration::from_hours(24));
    fixture.add_source_file("/home/anna/mail.pst", b"locked", 20);
    fixture
        .ports
        .file_system
        .make_unreadable(&absolute_path("/home/anna/mail.pst"));

    let (records, _) = fixture.run(plan).await;

    assert!(matches!(
        records[0].outcome(),
        Some(RunOutcome::PartialFailure { .. })
    ));
}
