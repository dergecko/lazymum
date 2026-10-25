//! The JSON documents the database stores, one type per aggregate.
//!
//! The layers never share types, so these mirror the domain and are read back through its constructors.

mod execution_record;
mod plan;
mod usb_device;
mod user_preferences;

use std::path::PathBuf;

use domain::absolute_path::AbsolutePath;
use domain::configuration::destination_group::{Destination, DestinationGroup};
use domain::configuration::source_group::SourceGroup;
use domain::ids::{DestinationGroupId, DeviceId, SourceGroupId};
use domain::name::Name;
use domain::relative_path::RelativePath;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub(super) use execution_record::{ExecutionRecordDocument, destination_key};
pub(super) use plan::PlanDocument;
pub(super) use usb_device::UsbDeviceDocument;
pub(super) use user_preferences::UserPreferencesDocument;

/// An aggregate's stored form.
pub(super) trait Document: Serialize + DeserializeOwned {
    type Aggregate;

    fn from_aggregate(aggregate: &Self::Aggregate) -> Self;

    /// Fails with a message when the stored data breaks a domain rule, i.e. is corrupt.
    fn into_aggregate(self) -> Result<Self::Aggregate, String>;
}

#[derive(Serialize, Deserialize)]
pub(super) struct SourceGroupDocument {
    id: Uuid,
    name: String,
    source_folders: Vec<PathBuf>,
}

impl Document for SourceGroupDocument {
    type Aggregate = SourceGroup;

    fn from_aggregate(group: &SourceGroup) -> Self {
        Self {
            id: group.id().as_uuid(),
            name: group.name().as_str().to_string(),
            source_folders: group
                .source_folders()
                .iter()
                .map(|folder| folder.as_path().to_path_buf())
                .collect(),
        }
    }

    fn into_aggregate(self) -> Result<SourceGroup, String> {
        let name = Name::new(&self.name).map_err(|error| error.to_string())?;
        let source_folders = self
            .source_folders
            .into_iter()
            .map(AbsolutePath::new)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        SourceGroup::new(SourceGroupId::from_uuid(self.id), name, source_folders)
            .map_err(|error| error.to_string())
    }
}

#[derive(Serialize, Deserialize)]
pub(super) enum DestinationDocument {
    LocalFolder {
        path: PathBuf,
    },
    UsbDrive {
        device_id: Uuid,
        subfolder: Option<String>,
    },
}

impl DestinationDocument {
    pub(super) fn from_destination(destination: &Destination) -> Self {
        match destination {
            Destination::LocalFolder { path } => Self::LocalFolder {
                path: path.as_path().to_path_buf(),
            },
            Destination::UsbDrive {
                device_id,
                subfolder,
            } => Self::UsbDrive {
                device_id: device_id.as_uuid(),
                subfolder: subfolder
                    .as_ref()
                    .map(|subfolder| subfolder.as_str().to_string()),
            },
        }
    }

    pub(super) fn into_destination(self) -> Result<Destination, String> {
        Ok(match self {
            Self::LocalFolder { path } => Destination::LocalFolder {
                path: AbsolutePath::new(path).map_err(|error| error.to_string())?,
            },
            Self::UsbDrive {
                device_id,
                subfolder,
            } => Destination::UsbDrive {
                device_id: DeviceId::from_uuid(device_id),
                subfolder: subfolder
                    .map(|subfolder| RelativePath::new(&subfolder))
                    .transpose()
                    .map_err(|error| error.to_string())?,
            },
        })
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct DestinationGroupDocument {
    id: Uuid,
    name: String,
    destinations: Vec<DestinationDocument>,
}

impl Document for DestinationGroupDocument {
    type Aggregate = DestinationGroup;

    fn from_aggregate(group: &DestinationGroup) -> Self {
        Self {
            id: group.id().as_uuid(),
            name: group.name().as_str().to_string(),
            destinations: group
                .destinations()
                .iter()
                .map(DestinationDocument::from_destination)
                .collect(),
        }
    }

    fn into_aggregate(self) -> Result<DestinationGroup, String> {
        let name = Name::new(&self.name).map_err(|error| error.to_string())?;
        let destinations = self
            .destinations
            .into_iter()
            .map(DestinationDocument::into_destination)
            .collect::<Result<Vec<_>, _>>()?;
        DestinationGroup::new(DestinationGroupId::from_uuid(self.id), name, destinations)
            .map_err(|error| error.to_string())
    }
}
