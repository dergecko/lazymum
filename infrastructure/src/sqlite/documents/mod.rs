//! The JSON documents the database stores, one type per aggregate.
//!
//! The layers never share types, so these mirror the domain and are read back through its constructors.

mod backup_place;
mod execution_record;
mod plan;
mod user_preferences;

use std::path::PathBuf;

use domain::absolute_path::AbsolutePath;
use domain::configuration::destinations::Destination;
use domain::configuration::sources::{Source, SourceName, Sources};
use domain::ids::BackupPlaceId;
use domain::relative_path::RelativePath;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub(super) use backup_place::BackupPlaceDocument;
pub(super) use execution_record::{ExecutionRecordDocument, destination_key};
pub(super) use plan::PlanDocument;
pub(super) use user_preferences::UserPreferencesDocument;

/// An aggregate's stored form.
pub(super) trait Document: Serialize + DeserializeOwned {
    type Aggregate;

    fn from_aggregate(aggregate: &Self::Aggregate) -> Self;

    /// Fails with a message when the stored data breaks a domain rule, i.e. is corrupt.
    fn into_aggregate(self) -> Result<Self::Aggregate, String>;
}

#[derive(Serialize, Deserialize)]
pub(super) struct SourceDocument {
    name: String,
    folder: PathBuf,
}

impl SourceDocument {
    pub(super) fn from_sources(sources: &Sources) -> Vec<Self> {
        sources
            .list()
            .iter()
            .map(|source| Self {
                name: source.name.as_str().to_string(),
                folder: source.folder.as_path().to_path_buf(),
            })
            .collect()
    }

    pub(super) fn into_sources(documents: Vec<Self>) -> Result<Sources, String> {
        let sources = documents
            .into_iter()
            .map(|source| {
                Ok(Source {
                    name: SourceName::new(&source.name).map_err(|error| error.to_string())?,
                    folder: AbsolutePath::new(source.folder).map_err(|error| error.to_string())?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        Sources::with_names(sources).map_err(|error| error.to_string())
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct DestinationDocument {
    place_id: Uuid,
    subfolder: Option<String>,
}

impl DestinationDocument {
    pub(super) fn from_destination(destination: &Destination) -> Self {
        Self {
            place_id: destination.place_id.as_uuid(),
            subfolder: destination
                .subfolder
                .as_ref()
                .map(|subfolder| subfolder.as_str().to_string()),
        }
    }

    pub(super) fn into_destination(self) -> Result<Destination, String> {
        Ok(Destination {
            place_id: BackupPlaceId::from_uuid(self.place_id),
            subfolder: self
                .subfolder
                .map(|subfolder| RelativePath::new(&subfolder))
                .transpose()
                .map_err(|error| error.to_string())?,
        })
    }
}
