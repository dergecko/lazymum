//! Creating, changing and deleting source groups, destination groups and backup plans.

mod destination_groups;
mod plans;
mod source_groups;

use std::sync::Arc;

pub use plans::PlanSettings;

use domain::configuration::backup_plan::{BackupPlan, DestinationInsideSource};
use domain::configuration::destination_group::{DestinationGroup, DestinationGroupError};
use domain::configuration::source_group::{SourceGroup, SourceGroupError};
use domain::name::Name;

use crate::ports::Ports;
use crate::ports::repository::{Aggregate, Repository, RepositoryError};
use crate::use_cases::EntityKind;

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

impl Named for BackupPlan {
    fn name(&self) -> &Name {
        BackupPlan::name(self)
    }
}

/// The stored aggregate with the id, or `NotFound`.
async fn find_existing<T: Aggregate>(
    repository: &impl Repository<T>,
    id: T::Id,
    kind: EntityKind,
) -> Result<T, ConfigurationError> {
    repository
        .find(id)
        .await?
        .ok_or(ConfigurationError::NotFound(kind))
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
        .any(|aggregate| Some(aggregate.id()) != except && names_match(aggregate.name(), name));
    if is_taken {
        return Err(ConfigurationError::NameTaken(name.clone()));
    }
    Ok(())
}

impl ConfigurationError {
    /// The group is used by these plans, listed by name.
    fn in_use_by(plans: &[BackupPlan]) -> Self {
        let mut plan_names: Vec<Name> = plans.iter().map(|plan| plan.name().clone()).collect();
        plan_names.sort();
        Self::InUse { plan_names }
    }
}

/// Whether two names count as the same, ignoring case.
fn names_match(first: &Name, second: &Name) -> bool {
    first.as_str().to_lowercase() == second.as_str().to_lowercase()
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::num::NonZeroU8;
    use std::sync::Arc;

    use domain::absolute_path::AbsolutePath;
    use domain::configuration::backup_plan::BackupPlan;
    use domain::configuration::destination_group::{Destination, DestinationGroup};
    use domain::configuration::retention_policy::RetentionPolicy;
    use domain::configuration::source_group::SourceGroup;
    use domain::ids::{BackupPlanId, DestinationGroupId, SourceGroupId};
    use domain::name::Name;
    use uuid::Uuid;

    use super::Configuration;
    use crate::ports::repository::Repository;
    use crate::testing::in_memory_ports::InMemoryPorts;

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

        pub(crate) async fn store_destination_group(
            &self,
            id: u128,
            name: &str,
            folders: &[&str],
        ) -> DestinationGroupId {
            let destinations = absolute_paths(folders)
                .into_iter()
                .map(|path| Destination::LocalFolder { path })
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
        paths
            .iter()
            .map(|path| {
                let path = if cfg!(windows) {
                    format!("C:{path}")
                } else {
                    path.to_string()
                };
                AbsolutePath::new(path).unwrap()
            })
            .collect()
    }

    pub(crate) fn source_group_id(number: u128) -> SourceGroupId {
        SourceGroupId::from_uuid(Uuid::from_u128(number))
    }

    pub(crate) fn destination_group_id(number: u128) -> DestinationGroupId {
        DestinationGroupId::from_uuid(Uuid::from_u128(number))
    }
}
