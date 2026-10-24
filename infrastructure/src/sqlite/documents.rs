//! The JSON documents the database stores, one type per aggregate.
//!
//! The layers never share types, so these mirror the domain and are read back through its constructors.

use std::path::PathBuf;

use domain::absolute_path::AbsolutePath;
use domain::configuration::source_group::SourceGroup;
use domain::ids::SourceGroupId;
use domain::name::Name;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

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
