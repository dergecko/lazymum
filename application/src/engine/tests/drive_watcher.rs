//! Backups started or readied when a registered drive is plugged in.

use api::ids::BackupPlaceId;
use api::views::{DestinationView, OutcomeView, TriggerView};
use domain::configuration::backup_place::{BackupPlace, PlaceKind};
use domain::configuration::backup_plan::UsbTriggerMode;
use domain::ids::BackupPlaceId as DomainDeviceId;
use domain::name::Name;
use domain::usb::marker_file::{Marker, marker_file_on};
use jiff::SignedDuration;
use uuid::Uuid;

use super::*;
use crate::ports::mounted_volumes::MountedVolume;
use crate::ports::repository::Repository;
use crate::testing::stored_plan::StoredPlan;

const STICK: &str = "/media/stick";

fn device_id() -> BackupPlaceId {
    BackupPlaceId(Uuid::from_u128(7))
}

/// Ports with a registered stick that isn't plugged in yet, and a source file to back up.
async fn ports_with_registered_stick() -> Arc<InMemoryPorts> {
    let ports = ports();
    ports.file_system.add_file(
        &absolute_path("/home/anna/notes.txt"),
        b"todo",
        at_second(0),
    );
    ports
        .backup_places
        .save(&BackupPlace::new(
            DomainDeviceId::from_uuid(device_id().0),
            Name::new("Blue stick").unwrap(),
            PlaceKind::UsbDrive,
        ))
        .await
        .unwrap();
    ports
}

async fn store_plan(ports: &InMemoryPorts, usb_trigger_mode: UsbTriggerMode) -> BackupPlanId {
    let mut plan = StoredPlan::default()
        .to(&["/mnt/nas"])
        .also_to_drive(7, None)
        .store(ports)
        .await;
    plan.change_usb_trigger_mode(usb_trigger_mode);
    ports.plans.save(&plan).await.unwrap();
    BackupPlanId(plan.id().as_uuid())
}

fn plug_in_stick(ports: &InMemoryPorts) {
    let marker = Marker {
        place_id: DomainDeviceId::from_uuid(device_id().0),
    };
    ports.file_system.add_file(
        &marker_file_on(&absolute_path(STICK)),
        marker.to_file_contents().as_bytes(),
        at_second(0),
    );
    ports.mounted_volumes.mount(MountedVolume {
        mount_path: absolute_path(STICK),
        label: "STICK".to_string(),
        could_be_external: true,
    });
}

/// Moves the clock on a second at a time until an event matches, whenever the watcher went to sleep.
async fn advance_until(fixture: &mut Fixture, matches: impl Fn(&Event) -> bool) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..100 {
        fixture.ports.clock.advance(SignedDuration::from_secs(1));
        while let Ok(Ok(event)) =
            tokio::time::timeout(Duration::from_millis(10), fixture.events.recv()).await
        {
            let is_match = matches(&event);
            events.push(event);
            if is_match {
                return events;
            }
        }
    }
    panic!("no matching event among {events:?}");
}

#[tokio::test]
async fn should_back_up_only_to_a_drive_when_it_is_plugged_in() {
    let ports = ports_with_registered_stick().await;
    let plan_id = store_plan(&ports, UsbTriggerMode::StartAtOnce).await;
    let mut fixture = Fixture::on(Arc::clone(&ports));

    plug_in_stick(&ports);
    advance_until(&mut fixture, |event| {
        *event == Event::RunFinished { plan_id }
    })
    .await;

    let history = fixture.history(plan_id).await;
    assert_eq!(history.len(), 1, "the NAS waits for its own turn");
    assert_eq!(history[0].trigger, TriggerView::UsbDrive);
    assert_eq!(history[0].outcome, Some(OutcomeView::Success));
    assert!(matches!(
        history[0].destination,
        Some(DestinationView { place_id: id, .. }) if id == device_id()
    ));
}

#[tokio::test]
async fn should_back_up_to_a_drive_plugged_in_before_the_start() {
    let ports = ports_with_registered_stick().await;
    let plan_id = store_plan(&ports, UsbTriggerMode::StartAtOnce).await;
    plug_in_stick(&ports);

    let mut fixture = Fixture::on(ports);
    advance_until(&mut fixture, |event| {
        *event == Event::RunFinished { plan_id }
    })
    .await;

    assert_eq!(
        fixture.history(plan_id).await[0].trigger,
        TriggerView::UsbDrive
    );
}

#[tokio::test]
async fn should_report_a_plan_ready_instead_when_it_asks_first() {
    let ports = ports_with_registered_stick().await;
    let plan_id = store_plan(&ports, UsbTriggerMode::AskFirst).await;
    let mut fixture = Fixture::on(Arc::clone(&ports));

    plug_in_stick(&ports);
    let events = advance_until(&mut fixture, |event| *event == Event::DrivesChanged).await;

    assert!(events.contains(&Event::PlanReady {
        plan_id,
        device_id: device_id(),
        drive_label: "Blue stick".to_string(),
    }));
    assert_eq!(fixture.history(plan_id).await, Vec::new());
}

#[tokio::test]
async fn should_tell_when_a_registered_drive_is_unplugged() {
    let ports = ports_with_registered_stick().await;
    store_plan(&ports, UsbTriggerMode::AskFirst).await;
    plug_in_stick(&ports);
    let mut fixture = Fixture::on(Arc::clone(&ports));
    advance_until(&mut fixture, |event| {
        matches!(event, Event::PlanReady { .. })
    })
    .await;

    ports.mounted_volumes.unmount(&absolute_path(STICK));
    let events = advance_until(&mut fixture, |event| {
        *event
            == Event::DriveDisconnected {
                device_id: device_id(),
            }
    })
    .await;

    assert!(!events.is_empty());
}

#[tokio::test]
async fn should_try_again_when_the_marker_can_not_be_read_right_after_mounting() {
    let ports = ports_with_registered_stick().await;
    let plan_id = store_plan(&ports, UsbTriggerMode::StartAtOnce).await;
    let marker = marker_file_on(&absolute_path(STICK));
    let mut fixture = Fixture::on(Arc::clone(&ports));
    plug_in_stick(&ports);
    ports.file_system.make_unreadable(&marker);
    advance_until(&mut fixture, |event| *event == Event::DrivesChanged).await;

    ports.file_system.make_readable(&marker);
    advance_until(&mut fixture, |event| {
        *event == Event::RunFinished { plan_id }
    })
    .await;

    assert_eq!(
        fixture.history(plan_id).await[0].trigger,
        TriggerView::UsbDrive
    );
}
