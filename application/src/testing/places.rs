//! Backup places for tests, with ids derived from what they are, so every test agrees on them.

use api::views::DestinationView;
use domain::configuration::backup_place::{BackupPlace, PlaceKind};
use domain::configuration::destination_group::Destination;
use domain::ids::BackupPlaceId;
use domain::name::Name;
use domain::relative_path::RelativePath;
use uuid::Uuid;

use crate::testing::paths::absolute_path;

/// The id of the folder place for the `/`-separated `folder`, the same for the same folder.
pub fn folder_place_id(folder: &str) -> BackupPlaceId {
    // FNV-1a, stable across Rust versions unlike the standard hasher.
    let hash = folder
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    BackupPlaceId::from_uuid(Uuid::from_u128((1 << 127) | u128::from(hash)))
}

/// The folder place for the `/`-separated `folder`, named after it.
pub fn folder_place(folder: &str) -> BackupPlace {
    BackupPlace::new(
        folder_place_id(folder),
        Name::new(folder).unwrap(),
        PlaceKind::Folder {
            path: absolute_path(folder),
        },
    )
}

/// The destination writing straight into the folder place for `folder`.
pub fn folder_destination(folder: &str) -> Destination {
    Destination {
        place_id: folder_place_id(folder),
        subfolder: None,
    }
}

/// [`folder_destination`] as the engine's callers send it.
pub fn folder_destination_view(folder: &str) -> DestinationView {
    DestinationView {
        place_id: api::ids::BackupPlaceId(folder_place_id(folder).as_uuid()),
        subfolder: None,
    }
}

/// The id of the drive place whose marker holds `drive`.
pub fn drive_place_id(drive: u128) -> BackupPlaceId {
    BackupPlaceId::from_uuid(Uuid::from_u128(drive))
}

/// The registered drive `drive`, named "Drive `drive`".
pub fn drive_place(drive: u128) -> BackupPlace {
    BackupPlace::new(
        drive_place_id(drive),
        Name::new(&format!("Drive {drive}")).unwrap(),
        PlaceKind::UsbDrive,
    )
}

/// The destination writing to the drive `drive`, into `subfolder` if given.
pub fn drive_destination(drive: u128, subfolder: Option<&str>) -> Destination {
    Destination {
        place_id: drive_place_id(drive),
        subfolder: subfolder.map(|subfolder| RelativePath::new(subfolder).unwrap()),
    }
}
