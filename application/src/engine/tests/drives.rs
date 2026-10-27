//! Listing and registering USB drives through the engine.

use api::ids::BackupPlaceId;
use api::messages::RejectionReason;
use api::views::{BackupPlaceView, ConnectedDriveView, PlaceKindView};
use domain::configuration::backup_place::{BackupPlace, PlaceKind};
use domain::ids::BackupPlaceId as DomainDeviceId;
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
    let stick = BackupPlaceView {
        id: device_id,
        name: "Blue stick".to_string(),
        kind: PlaceKindView::UsbDrive,
    };
    assert_eq!(
        connected_drives(&fixture).await[0].registered,
        Some(stick.clone())
    );
    assert_eq!(
        fixture.query(Query::ListBackupPlaces).await,
        QueryResult::BackupPlaces(vec![stick])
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
async fn should_list_every_backup_place_by_name() {
    let fixture = Fixture::new();
    let nas = PlaceKind::Folder {
        path: absolute_path("/mnt/nas"),
    };
    for (id, label, kind) in [
        (1, "Red disk", PlaceKind::UsbDrive),
        (2, "blue stick", PlaceKind::UsbDrive),
        (3, "NAS", nas),
    ] {
        fixture
            .ports
            .backup_places
            .save(&BackupPlace::new(
                DomainDeviceId::from_uuid(Uuid::from_u128(id)),
                Name::new(label).unwrap(),
                kind,
            ))
            .await
            .unwrap();
    }

    let answer = fixture.query(Query::ListBackupPlaces).await;

    let QueryResult::BackupPlaces(places) = answer else {
        panic!("no places: {answer:?}");
    };
    let ids: Vec<BackupPlaceId> = places.iter().map(|place| place.id).collect();
    assert_eq!(
        ids,
        vec![
            BackupPlaceId(Uuid::from_u128(2)),
            BackupPlaceId(Uuid::from_u128(3)),
            BackupPlaceId(Uuid::from_u128(1))
        ],
        "blue stick, NAS, Red disk"
    );
}
