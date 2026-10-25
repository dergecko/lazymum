//! Throwing away unfinished snapshots so the next run starts fresh.

use super::*;

#[tokio::test]
async fn should_delete_unfinished_snapshots_on_every_destination() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture
        .store_plan(&["/home/anna"], &["/mnt/nas", "/mnt/usb"], 3)
        .await;
    for destination in ["/mnt/nas", "/mnt/usb"] {
        fixture.add_snapshot_file(
            destination,
            plan,
            &unfinished(UNFINISHED_NAME),
            "/home/anna/a.txt",
            b"a",
            10,
        );
    }

    fixture
        .backup_run
        .discard_unfinished_snapshots(plan)
        .await
        .unwrap();

    for destination in ["/mnt/nas", "/mnt/usb"] {
        assert_eq!(
            fixture.snapshot_names(destination, plan).await,
            Vec::<String>::new(),
            "nothing unfinished left on {destination}"
        );
    }
}

#[tokio::test]
async fn should_keep_finished_snapshots_when_starting_over() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        "2026-05-11T10-00-00+0200",
        "/home/anna/a.txt",
        b"a",
        10,
    );
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished(UNFINISHED_NAME),
        "/home/anna/a.txt",
        b"a",
        10,
    );

    fixture
        .backup_run
        .discard_unfinished_snapshots(plan)
        .await
        .unwrap();

    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec!["2026-05-11T10-00-00+0200".to_string()]
    );
}

#[tokio::test]
async fn should_start_a_fresh_snapshot_after_starting_over() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture
        .store_earlier_attempt(50, plan, "/mnt/nas", RunOutcome::Stopped)
        .await;
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished(UNFINISHED_NAME),
        "/home/anna/a.txt",
        b"a",
        10,
    );
    fixture
        .backup_run
        .discard_unfinished_snapshots(plan)
        .await
        .unwrap();

    let (records, _) = fixture.run(plan).await;

    assert_eq!(records[0].resumed_from(), None);
    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![FIRST_SNAPSHOT.to_string()]
    );
}

#[tokio::test]
async fn should_refuse_to_start_over_an_unknown_plan() {
    let fixture = Fixture::new();

    let result = fixture
        .backup_run
        .discard_unfinished_snapshots(BackupPlanId::from_uuid(Uuid::from_u128(999)))
        .await;

    assert_eq!(result, Err(BackupRunError::NotFound(EntityKind::Plan)));
}

#[tokio::test]
async fn should_mark_the_latest_run_so_it_no_longer_offers_to_resume() {
    let fixture = Fixture::new();
    let plan = fixture
        .store_plan(&["/home/anna"], &["/mnt/nas", "/mnt/unplugged"], 3)
        .await;
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished(UNFINISHED_NAME),
        "/home/anna/a.txt",
        b"a",
        10,
    );
    let on_nas = fixture
        .store_earlier_attempt(10, plan, "/mnt/nas", RunOutcome::Stopped)
        .await;
    let on_unplugged = fixture
        .store_earlier_attempt(11, plan, "/mnt/unplugged", RunOutcome::Stopped)
        .await;

    fixture
        .backup_run
        .discard_unfinished_snapshots(plan)
        .await
        .unwrap();

    let on_nas = fixture.ports.history.find(on_nas).await.unwrap().unwrap();
    let on_unplugged = fixture
        .ports
        .history
        .find(on_unplugged)
        .await
        .unwrap()
        .unwrap();
    assert!(on_nas.is_unfinished_snapshot_discarded());
    assert!(!on_nas.leaves_resumable_snapshot());
    assert!(
        on_unplugged.leaves_resumable_snapshot(),
        "a destination that wasn't reachable still has its unfinished snapshot"
    );
}
