//! Creating, changing and deleting source groups, destination groups, backup places and plans.

mod backup_places;
mod destination_groups;
mod plan_with_groups;
mod plans;
mod source_groups;

use std::sync::Arc;

pub use plan_with_groups::{DestinationChoice, PlanWithGroups};
pub use plans::PlanSettings;

use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_place::{BackupPlace, BackupPlaceError};
use domain::configuration::backup_plan::{BackupPlan, DestinationInsideSource};
use domain::configuration::destination_group::{DestinationGroup, DestinationGroupError};
use domain::configuration::source_group::{SourceGroup, SourceGroupError};
use domain::name::Name;

use crate::ports::Ports;
use crate::ports::repository::{Aggregate, Repository, RepositoryError};
use crate::use_cases::{EntityKind, LookupError, find_existing};

/// Reasons a configuration change was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConfigurationError {
    /// No source group, destination group or plan with the given id exists.
    #[error("{0:?} not found")]
    NotFound(EntityKind),
    /// Another item of the same kind already has this name.
    #[error("the name `{0}` is already taken")]
    NameTaken(Name),
    /// The group is used by plans and can't be deleted.
    #[error("still used by the plans {plan_names:?}")]
    InUse {
        /// Names of the plans using it.
        plan_names: Vec<Name>,
    },
    /// The source folders are invalid.
    #[error(transparent)]
    InvalidSourceGroup(#[from] SourceGroupError),
    /// The destinations are invalid.
    #[error(transparent)]
    InvalidDestinationGroup(#[from] DestinationGroupError),
    /// A plan would write into one of its own source folders.
    #[error(transparent)]
    DestinationInsideSource(#[from] DestinationInsideSource),
    /// Another backup place is this folder already.
    #[error("`{0}` is saved as a backup place already")]
    FolderAlreadySaved(AbsolutePath),
    /// The change doesn't fit the kind of place.
    #[error(transparent)]
    InvalidBackupPlace(#[from] BackupPlaceError),
    /// The storage failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// Configuration use cases, sharing the ports they work on.
pub struct Configuration<P: Ports> {
    ports: Arc<P>,
}

impl<P: Ports> Configuration<P> {
    /// Creates the use cases on top of the given ports.
    pub fn new(ports: Arc<P>) -> Self {
        Self { ports }
    }

    /// The local folders the group writes to, for checking them against source folders.
    ///
    /// `unsaved_places` are places saved together with the group, looked at before the stored ones.
    async fn local_folders_of(
        &self,
        destination_group: &DestinationGroup,
        unsaved_places: &[BackupPlace],
    ) -> Result<Vec<AbsolutePath>, ConfigurationError> {
        let mut folders = Vec::new();
        for destination in destination_group.destinations() {
            let place = match unsaved_places
                .iter()
                .find(|place| place.id() == destination.place_id)
            {
                Some(place) => place.clone(),
                None => {
                    find_existing(
                        self.ports.backup_places(),
                        destination.place_id,
                        EntityKind::BackupPlace,
                    )
                    .await?
                }
            };
            folders.extend(place.local_folder(destination.subfolder.as_ref()));
        }
        Ok(folders)
    }

    async fn plans_matching(
        &self,
        predicate: impl Fn(&BackupPlan) -> bool,
    ) -> Result<Vec<BackupPlan>, RepositoryError> {
        Ok(self
            .ports
            .plans()
            .list()
            .await?
            .into_iter()
            .filter(|plan| predicate(plan))
            .collect())
    }
}

/// Aggregates the user names. Names are unique per kind.
trait Named {
    fn name(&self) -> &Name;
}

impl Named for SourceGroup {
    fn name(&self) -> &Name {
        SourceGroup::name(self)
    }
}

impl Named for DestinationGroup {
    fn name(&self) -> &Name {
        DestinationGroup::name(self)
    }
}

impl Named for BackupPlace {
    fn name(&self) -> &Name {
        BackupPlace::name(self)
    }
}

impl Named for BackupPlan {
    fn name(&self) -> &Name {
        BackupPlan::name(self)
    }
}

/// Fails when another aggregate of the same kind has the name, ignoring case.
async fn ensure_name_is_free<T: Aggregate + Named>(
    repository: &impl Repository<T>,
    name: &Name,
    except: Option<T::Id>,
) -> Result<(), ConfigurationError> {
    let is_taken = repository
        .list()
        .await?
        .iter()
        .any(|aggregate| Some(aggregate.id()) != except && aggregate.name().is_same_as(name));
    if is_taken {
        return Err(ConfigurationError::NameTaken(name.clone()));
    }
    Ok(())
}

impl From<LookupError> for ConfigurationError {
    fn from(error: LookupError) -> Self {
        match error {
            LookupError::NotFound(kind) => Self::NotFound(kind),
            LookupError::Repository(error) => Self::Repository(error),
        }
    }
}

impl ConfigurationError {
    /// The group is used by these plans, listed by name.
    fn in_use_by(plans: &[BackupPlan]) -> Self {
        let mut plan_names: Vec<Name> = plans.iter().map(|plan| plan.name().clone()).collect();
        plan_names.sort();
        Self::InUse { plan_names }
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::num::NonZeroU8;
    use std::sync::Arc;

    use domain::absolute_path::AbsolutePath;
    use domain::configuration::backup_plan::BackupPlan;
    use domain::configuration::destination_group::DestinationGroup;
    use domain::configuration::retention_policy::RetentionPolicy;
    use domain::configuration::source_group::SourceGroup;
    use domain::ids::{BackupPlanId, DestinationGroupId, SourceGroupId};
    use domain::name::Name;
    use uuid::Uuid;

    use super::Configuration;
    use crate::ports::repository::Repository;
    use crate::testing::in_memory_ports::InMemoryPorts;
    use crate::testing::paths::absolute_path;
    use crate::testing::places::{folder_destination, folder_place};

    /// Configuration use cases on fakes, with access to the fakes.
    pub(crate) struct Fixture {
        pub(crate) ports: Arc<InMemoryPorts>,
        pub(crate) configuration: Configuration<InMemoryPorts>,
    }

    impl Fixture {
        pub(crate) fn new() -> Self {
            // Ids from the generator start at 1, stored test data uses 100 and up.
            let ports = Arc::new(InMemoryPorts::starting_at(
                "2026-05-12T10:00[Europe/Berlin]".parse().unwrap(),
            ));
            let configuration = Configuration::new(Arc::clone(&ports));
            Self {
                ports,
                configuration,
            }
        }

        pub(crate) async fn store_source_group(
            &self,
            id: u128,
            name: &str,
            folders: &[&str],
        ) -> SourceGroupId {
            let group = SourceGroup::new(
                source_group_id(id),
                self::name(name),
                absolute_paths(folders),
            )
            .unwrap();
            self.ports.source_groups.save(&group).await.unwrap();
            group.id()
        }

        /// Stores a folder place for each `/`-separated folder, as picking them would.
        pub(crate) async fn store_folder_places(&self, folders: &[&str]) {
            for folder in folders {
                self.ports
                    .backup_places
                    .save(&folder_place(folder))
                    .await
                    .unwrap();
            }
        }

        /// The folders the group's destinations write to, `None` for drives.
        pub(crate) async fn stored_folders(&self, group: &DestinationGroup) -> Vec<AbsolutePath> {
            let mut folders = Vec::new();
            for destination in group.destinations() {
                let place = self
                    .ports
                    .backup_places
                    .find(destination.place_id)
                    .await
                    .unwrap()
                    .expect("the place is stored");
                folders.extend(place.local_folder(destination.subfolder.as_ref()));
            }
            folders
        }

        pub(crate) async fn store_destination_group(
            &self,
            id: u128,
            name: &str,
            folders: &[&str],
        ) -> DestinationGroupId {
            self.store_folder_places(folders).await;
            let destinations = folders
                .iter()
                .map(|folder| folder_destination(folder))
                .collect();
            let group =
                DestinationGroup::new(destination_group_id(id), self::name(name), destinations)
                    .unwrap();
            self.ports.destination_groups.save(&group).await.unwrap();
            group.id()
        }

        pub(crate) async fn store_plan(
            &self,
            id: u128,
            name: &str,
            source_group_id: SourceGroupId,
            destination_group_id: DestinationGroupId,
        ) -> BackupPlanId {
            let plan = BackupPlan::new(
                BackupPlanId::from_uuid(Uuid::from_u128(id)),
                self::name(name),
                source_group_id,
                destination_group_id,
                None,
                RetentionPolicy::new(NonZeroU8::new(3).unwrap()),
            );
            self.ports.plans.save(&plan).await.unwrap();
            plan.id()
        }
    }

    pub(crate) fn name(text: &str) -> Name {
        Name::new(text).unwrap()
    }

    pub(crate) fn absolute_paths(paths: &[&str]) -> Vec<AbsolutePath> {
        paths.iter().map(|path| absolute_path(path)).collect()
    }

    pub(crate) fn source_group_id(number: u128) -> SourceGroupId {
        SourceGroupId::from_uuid(Uuid::from_u128(number))
    }

    pub(crate) fn destination_group_id(number: u128) -> DestinationGroupId {
        DestinationGroupId::from_uuid(Uuid::from_u128(number))
    }
}
