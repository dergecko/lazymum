//! The stored form of backup places.

use std::path::PathBuf;

use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_place::{BackupPlace, PlaceKind};
use domain::ids::BackupPlaceId;
use domain::name::Name;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::Document;

#[derive(Serialize, Deserialize)]
pub(in crate::sqlite) struct BackupPlaceDocument {
    id: Uuid,
    name: String,
    kind: PlaceKindDocument,
}

#[derive(Serialize, Deserialize)]
enum PlaceKindDocument {
    Folder { path: PathBuf },
    UsbDrive,
}

impl Document for BackupPlaceDocument {
    type Aggregate = BackupPlace;

    fn from_aggregate(place: &BackupPlace) -> Self {
        Self {
            id: place.id().as_uuid(),
            name: place.name().as_str().to_string(),
            kind: match place.kind() {
                PlaceKind::Folder { path } => PlaceKindDocument::Folder {
                    path: path.as_path().to_path_buf(),
                },
                PlaceKind::UsbDrive => PlaceKindDocument::UsbDrive,
            },
        }
    }

    fn into_aggregate(self) -> Result<BackupPlace, String> {
        let kind = match self.kind {
            PlaceKindDocument::Folder { path } => PlaceKind::Folder {
                path: AbsolutePath::new(path).map_err(|error| error.to_string())?,
            },
            PlaceKindDocument::UsbDrive => PlaceKind::UsbDrive,
        };
        Ok(BackupPlace::new(
            BackupPlaceId::from_uuid(self.id),
            Name::new(&self.name).map_err(|error| error.to_string())?,
            kind,
        ))
    }
}
