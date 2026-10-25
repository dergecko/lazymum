//! Listing and registering USB drives through the engine.

use api::ids::DeviceId;
use api::messages::RejectionReason;
use api::views::{ConnectedDriveView, UsbDeviceView};
use domain::configuration::usb_device::UsbDevice;
use domain::ids::DeviceId as DomainDeviceId;
use domain::name::Name;
use uuid::Uuid;

use super::*;
use crate::ports::mounted_volumes::MountedVolume;
use crate::ports::repository::Repository;

fn plug_in_stick(fixture: &Fixture) {
    fixture
        .ports
        .file_system
        .add_directory(&absolute_path("/media/stick"));
    fixture.ports.mounted_volumes.mount(MountedVolume {
        mount_path: absolute_path("/media/stick"),
        label: "STICK".to_string(),
        could_be_external: true,
    });
}

async fn connected_drives(fixture: &Fixture) -> Vec<ConnectedDriveView> {
    match fixture.query(Query::ListConnectedDrives).await {
        QueryResult::ConnectedDrives(drives) => drives,
        other => panic!("no drives: {other:?}"),
    }
}

#[tokio::test]
async fn should_register_a_connected_drive_and_list_it_as_registered() {
    let mut fixture = Fixture::new();
    plug_in_stick(&fixture);
    assert_eq!(connected_drives(&fixture).await[0].registered, None);

    let accepted = fixture
        .command(Command::RegisterUsbDrive {
            mount_path: path("/media/stick"),
            label: "Blue stick".to_string(),
        })
        .await;

    let Ok(CommandAccepted::UsbDriveRegistered(device_id)) = accepted else {
        panic!("not registered: {accepted:?}");
    };
    let stick = UsbDeviceView {
        id: device_id,
        label: "Blue stick".to_string(),
    };
    assert_eq!(
        connected_drives(&fixture).await[0].registered,
        Some(stick.clone())
    );
    assert_eq!(
        fixture.query(Query::ListRegisteredDrives).await,
        QueryResult::RegisteredDrives(vec![stick])
    );
    assert!(
        fixture
            .published_events()
            .contains(&Event::ConfigurationChanged)
    );
}

#[tokio::test]
async fn should_refuse_to_register_a_drive_that_is_not_plugged_in() {
    let fixture = Fixture::new();

    let result = fixture
        .command(Command::RegisterUsbDrive {
            mount_path: path("/media/stick"),
            label: "Blue stick".to_string(),
        })
        .await;

    assert_eq!(
        result,
        Err(CommandRejected {
            reason: RejectionReason::DriveNotMounted {
                mount_path: path("/media/stick")
            }
        })
    );
}

#[tokio::test]
async fn should_list_registered_drives_by_name() {
    let fixture = Fixture::new();
    for (id, label) in [(1, "Red disk"), (2, "blue stick")] {
        fixture
            .ports
            .usb_devices
            .save(&UsbDevice::new(
                DomainDeviceId::from_uuid(Uuid::from_u128(id)),
                Name::new(label).unwrap(),
            ))
            .await
            .unwrap();
    }

    let answer = fixture.query(Query::ListRegisteredDrives).await;

    let QueryResult::RegisteredDrives(drives) = answer else {
        panic!("no drives: {answer:?}");
    };
    let ids: Vec<DeviceId> = drives.iter().map(|drive| drive.id).collect();
    assert_eq!(
        ids,
        vec![DeviceId(Uuid::from_u128(2)), DeviceId(Uuid::from_u128(1))]
    );
}
