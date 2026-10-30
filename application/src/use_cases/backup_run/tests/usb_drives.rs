//! Backing up to registered USB drives wherever they are mounted, and drives unplugged during a run.

use std::sync::atomic::{AtomicBool, Ordering};

use domain::configuration::backup_plan::DestinationInsideSource;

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
async fn should_not_back_up_to_a_drive_mounted_inside_a_source_folder() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    fixture.plug_in_drive(7, "/home/anna/stick");
    let plan = StoredPlan::default()
        .to_drive(7, Some("Backups"))
        .store(&fixture.ports)
        .await
        .id();

    let (records, _) = fixture.run(plan).await;

    assert_eq!(
        records[0].outcome(),
        Some(&RunOutcome::Failed(FailureReason::DestinationInsideSource(
            DestinationInsideSource {
                destination: absolute_path("/home/anna/stick/Backups"),
                source_folder: absolute_path("/home/anna"),
            }
        )))
    );
    assert_eq!(
        fixture
            .snapshot_names("/home/anna/stick/Backups", plan)
            .await,
        Vec::<String>::new()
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

#[tokio::test]
async fn should_find_a_drive_again_when_it_is_mounted_at_another_path() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    fixture.plug_in_drive(7, STICK);
    let plan = StoredPlan::default()
        .to_drive(7, None)
        .store(&fixture.ports)
        .await
        .id();
    fixture.run(plan).await;

    // Plugged in again later, the operating system mounts the same drive somewhere else.
    fixture
        .ports
        .file_system
        .rename(&absolute_path(STICK), &absolute_path("/media/stick1"))
        .await
        .unwrap();
    fixture.ports.mounted_volumes.unmount(&absolute_path(STICK));
    fixture.ports.mounted_volumes.mount(MountedVolume {
        mount_path: absolute_path("/media/stick1"),
        label: "STICK".to_string(),
        could_be_external: true,
    });
    fixture.ports.clock.advance(SignedDuration::from_hours(1));
    fixture.add_source_file("/home/anna/b.txt", b"b", 20);
    let (records, _) = fixture.run(plan).await;

    let second_snapshot = "2026-05-12T11-00-00+0200";
    assert_eq!(records[0].outcome(), Some(&RunOutcome::Success));
    assert_eq!(
        fixture.snapshot_names("/media/stick1", plan).await,
        vec![FIRST_SNAPSHOT, second_snapshot]
    );
    assert!(fixture.ports.file_system.are_hard_linked(
        &fixture.snapshot_file("/media/stick1", plan, FIRST_SNAPSHOT, "/home/anna/a.txt"),
        &fixture.snapshot_file("/media/stick1", plan, second_snapshot, "/home/anna/a.txt"),
    ));
}

#[tokio::test]
async fn should_back_up_only_to_the_drive_that_was_plugged_in() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    fixture.plug_in_drive(7, STICK);
    let plan = StoredPlan::default()
        .to(&["/mnt/nas"])
        .also_to_drive(7, None)
        .store(&fixture.ports)
        .await
        .id();

    let records = fixture.run_only_to_drive(plan, 7).await;

    assert_eq!(records.len(), 1);
    assert!(records[0].destination().is_some_and(|destination| {
        destination.is_at(BackupPlaceId::from_uuid(Uuid::from_u128(7)))
    }));
    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        Vec::<String>::new(),
        "the NAS waits for its own turn"
    );
}
