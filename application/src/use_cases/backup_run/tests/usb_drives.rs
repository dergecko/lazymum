//! Backing up to registered USB drives wherever they are mounted, and drives unplugged during a run.

use std::sync::atomic::{AtomicBool, Ordering};

use super::*;

const STICK: &str = "/media/stick";

#[tokio::test]
async fn should_back_up_to_a_registered_drive_wherever_it_is_mounted() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    fixture.plug_in_drive(7, STICK);
    let plan = StoredPlan::default()
        .to_drive(7, Some("Backups"))
        .store(&fixture.ports)
        .await
        .id();

    let (records, _) = fixture.run(plan).await;

    assert_eq!(records[0].outcome(), Some(&RunOutcome::Success));
    assert_eq!(
        fixture
            .ports
            .file_system
            .file_contents(&fixture.snapshot_file(
                "/media/stick/Backups",
                plan,
                FIRST_SNAPSHOT,
                "/home/anna/a.txt"
            )),
        Some(b"a".to_vec())
    );
}

#[tokio::test]
async fn should_report_a_drive_that_is_not_plugged_in_as_not_available() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    fixture.plug_in_drive(8, "/media/other");
    let plan = StoredPlan::default()
        .to_drive(7, None)
        .store(&fixture.ports)
        .await
        .id();

    let (records, _) = fixture.run(plan).await;

    assert_eq!(
        records[0].outcome(),
        Some(&RunOutcome::Failed(FailureReason::DestinationUnreachable))
    );
}

#[tokio::test]
async fn should_keep_the_snapshot_of_a_drive_unplugged_during_the_run_and_continue_it_later() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    fixture.add_source_file("/home/anna/b.txt", b"b", 10);
    fixture.plug_in_drive(7, STICK);
    let plan = StoredPlan::default()
        .to_drive(7, None)
        .store(&fixture.ports)
        .await
        .id();
    let ports = Arc::downgrade(&fixture.ports);
    let is_unplugged = AtomicBool::new(false);
    fixture.ports.file_system.run_before_copy(move |_| {
        if !is_unplugged.swap(true, Ordering::SeqCst)
            && let Some(ports) = ports.upgrade()
        {
            ports.file_system.unplug(&absolute_path(STICK));
            ports.mounted_volumes.unmount(&absolute_path(STICK));
        }
    });

    let (interrupted, _) = fixture.run(plan).await;
    fixture.plug_in_again(STICK);
    let (continued, _) = fixture.run(plan).await;

    assert_eq!(
        interrupted[0].outcome(),
        Some(&RunOutcome::Failed(FailureReason::DeviceRemoved))
    );
    assert_eq!(continued[0].resumed_from(), Some(interrupted[0].id()));
    assert_eq!(continued[0].outcome(), Some(&RunOutcome::Success));
    assert_eq!(
        fixture.snapshot_names(STICK, plan).await,
        vec![FIRST_SNAPSHOT]
    );
}

#[tokio::test]
async fn should_report_a_failure_on_a_drive_that_is_still_plugged_in_as_it_is() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    fixture.ports.file_system.set_free_space_in_bytes(0);
    fixture.plug_in_drive(7, STICK);
    let plan = StoredPlan::default()
        .to_drive(7, None)
        .store(&fixture.ports)
        .await
        .id();

    let (records, _) = fixture.run(plan).await;

    assert!(matches!(
        records[0].outcome(),
        Some(RunOutcome::Failed(FailureReason::InsufficientSpace(_)))
    ));
}
