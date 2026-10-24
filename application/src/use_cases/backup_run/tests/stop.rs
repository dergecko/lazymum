//! Stopping a run and continuing it later.

use super::*;

/// A stop token that is triggered when the run starts copying the file at `source_path`.
fn stop_when_copying(fixture: &Fixture, source_path: &str) -> CancellationToken {
    let stop = CancellationToken::new();
    let trigger = stop.clone();
    let watched = absolute_path(source_path);
    fixture.ports.file_system.run_before_copy(move |source| {
        if *source == watched {
            trigger.cancel();
        }
    });
    stop
}

#[tokio::test]
async fn should_keep_the_unfinished_snapshot_and_record_stopped_when_stopped() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"aa", 10);
    fixture.add_source_file("/home/anna/b.txt", b"bbb", 10);
    fixture.add_source_file("/home/anna/c.txt", b"cccc", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let stop = stop_when_copying(&fixture, "/home/anna/b.txt");

    let (records, _) = fixture.run_with_stop(plan, stop).await;

    assert_eq!(records[0].outcome(), Some(&RunOutcome::Stopped));
    assert_eq!(records[0].statistics().unwrap().bytes_copied, 5);
    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![unfinished(FIRST_SNAPSHOT)],
        "the unfinished snapshot is kept for the next run"
    );
    let unfinished_snapshot = unfinished(FIRST_SNAPSHOT);
    let in_unfinished = |file| {
        fixture
            .ports
            .file_system
            .file_contents(&fixture.snapshot_file("/mnt/nas", plan, &unfinished_snapshot, file))
    };
    assert_eq!(in_unfinished("/home/anna/a.txt"), Some(b"aa".to_vec()));
    assert_eq!(in_unfinished("/home/anna/b.txt"), Some(b"bbb".to_vec()));
    assert_eq!(in_unfinished("/home/anna/c.txt"), None);
}

#[tokio::test]
async fn should_continue_where_a_stopped_run_left_off() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"aa", 10);
    fixture.add_source_file("/home/anna/b.txt", b"bbb", 10);
    fixture.add_source_file("/home/anna/c.txt", b"cccc", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let stop = stop_when_copying(&fixture, "/home/anna/b.txt");
    let (stopped, _) = fixture.run_with_stop(plan, stop).await;
    fixture.ports.file_system.run_before_copy(|_| {});
    fixture.ports.clock.advance(SignedDuration::from_mins(5));

    let (records, _) = fixture.run(plan).await;

    assert_eq!(records[0].outcome(), Some(&RunOutcome::Success));
    assert_eq!(records[0].resumed_from(), Some(stopped[0].id()));
    assert_eq!(records[0].statistics().unwrap().bytes_copied, 4);
    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![FIRST_SNAPSHOT.to_string()]
    );
}

#[tokio::test]
async fn should_not_start_further_destinations_after_a_stop() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture
        .store_plan(&["/home/anna"], &["/mnt/nas", "/mnt/usb"], 3)
        .await;
    let stop = stop_when_copying(&fixture, "/home/anna/a.txt");

    let (records, _) = fixture.run_with_stop(plan, stop).await;

    assert_eq!(
        records.len(),
        1,
        "only the destination that was running has a record"
    );
    assert_eq!(
        fixture.snapshot_names("/mnt/usb", plan).await,
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn should_not_start_at_all_when_stopped_before_running() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let stop = CancellationToken::new();
    stop.cancel();

    let (records, _) = fixture.run_with_stop(plan, stop).await;

    assert_eq!(records, Vec::new());
    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        Vec::<String>::new()
    );
}
