//! Use cases for destination groups.

use domain::configuration::backup_plan::check_destinations_outside_sources;
use domain::configuration::destination_group::{Destination, DestinationGroup};
use domain::ids::DestinationGroupId;
use domain::name::Name;

use super::{Configuration, ConfigurationError, names_match};
use crate::ports::Ports;
use crate::ports::id_generator::IdGenerator;
use crate::ports::repository::Repository;
use crate::use_cases::EntityKind;

impl<P: Ports> Configuration<P> {
    /// Creates a destination group with a name no other destination group has.
    pub async fn create_destination_group(
        &self,
        name: Name,
        destinations: Vec<Destination>,
    ) -> Result<DestinationGroupId, ConfigurationError> {
        self.ensure_destination_group_name_is_free(&name, None)
            .await?;
        let id = DestinationGroupId::from_uuid(self.ports.id_generator().new_uuid());
        let group = DestinationGroup::new(id, name, destinations)?;
        self.ports.destination_groups().save(&group).await?;
        Ok(id)
    }

    /// Renames a destination group and replaces its destinations, re-checking every plan that uses it.
    pub async fn update_destination_group(
        &self,
        id: DestinationGroupId,
        name: Name,
        destinations: Vec<Destination>,
    ) -> Result<(), ConfigurationError> {
        let mut group = self
            .ports
            .destination_groups()
            .find(id)
            .await?
            .ok_or(ConfigurationError::NotFound(EntityKind::DestinationGroup))?;
        self.ensure_destination_group_name_is_free(&name, Some(id))
            .await?;
        group.rename(name);
        group.replace_destinations(destinations)?;
        for plan in self
            .plans_matching(|plan| plan.destination_group_id() == id)
            .await?
        {
            if let Some(source_group) = self
                .ports
                .source_groups()
                .find(plan.source_group_id())
                .await?
            {
                check_destinations_outside_sources(&source_group, &group)?;
            }
        }
        self.ports.destination_groups().save(&group).await?;
        Ok(())
    }

    /// Deletes a destination group no plan uses.
    pub async fn delete_destination_group(
        &self,
        id: DestinationGroupId,
    ) -> Result<(), ConfigurationError> {
        let using_plans = self
            .plans_matching(|plan| plan.destination_group_id() == id)
            .await?;
        if !using_plans.is_empty() {
            return Err(ConfigurationError::in_use_by(&using_plans));
        }
        self.ports.destination_groups().delete(id).await?;
        Ok(())
    }

    async fn ensure_destination_group_name_is_free(
        &self,
        name: &Name,
        except: Option<DestinationGroupId>,
    ) -> Result<(), ConfigurationError> {
        let is_taken = self
            .ports
            .destination_groups()
            .list()
            .await?
            .iter()
            .any(|group| Some(group.id()) != except && names_match(group.name(), name));
        if is_taken {
            return Err(ConfigurationError::NameTaken(name.clone()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use domain::configuration::backup_plan::DestinationInsideSource;
    use domain::configuration::destination_group::DestinationGroupError;
    use uuid::Uuid;

    use super::*;
    use crate::use_cases::configuration::test_support::{
        Fixture, absolute_paths, destination_group_id, name,
    };

    fn local_folders(paths: &[&str]) -> Vec<Destination> {
        absolute_paths(paths)
            .into_iter()
            .map(|path| Destination::LocalFolder { path })
            .collect()
    }

    #[tokio::test]
    async fn should_create_and_store_destination_group() {
        let fixture = Fixture::new();

        let id = fixture
            .configuration
            .create_destination_group(name("NAS"), local_folders(&["/mnt/nas"]))
            .await
            .unwrap();

        let stored = fixture
            .ports
            .destination_groups
            .find(id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(id, DestinationGroupId::from_uuid(Uuid::from_u128(1)));
        assert_eq!(stored.name(), &name("NAS"));
        assert_eq!(stored.destinations(), local_folders(&["/mnt/nas"]));
    }

    #[tokio::test]
    async fn should_reject_destination_group_name_taken_regardless_of_case() {
        let fixture = Fixture::new();
        fixture
            .store_destination_group(200, "NAS", &["/mnt/nas"])
            .await;

        let result = fixture
            .configuration
            .create_destination_group(name("nas"), local_folders(&["/mnt/other"]))
            .await;

        assert_eq!(result, Err(ConfigurationError::NameTaken(name("nas"))));
    }

    #[tokio::test]
    async fn should_reject_invalid_destinations() {
        let fixture = Fixture::new();

        let result = fixture
            .configuration
            .create_destination_group(name("NAS"), Vec::new())
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::InvalidDestinationGroup(
                DestinationGroupError::NoDestinations
            ))
        );
    }

    #[tokio::test]
    async fn should_update_name_and_destinations() {
        let fixture = Fixture::new();
        let id = fixture
            .store_destination_group(200, "NAS", &["/mnt/nas"])
            .await;

        fixture
            .configuration
            .update_destination_group(id, name("Server"), local_folders(&["/mnt/server"]))
            .await
            .unwrap();

        let stored = fixture
            .ports
            .destination_groups
            .find(id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.name(), &name("Server"));
        assert_eq!(stored.destinations(), local_folders(&["/mnt/server"]));
    }

    #[tokio::test]
    async fn should_reject_updating_unknown_destination_group() {
        let fixture = Fixture::new();

        let result = fixture
            .configuration
            .update_destination_group(
                destination_group_id(200),
                name("NAS"),
                local_folders(&["/mnt/nas"]),
            )
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::NotFound(EntityKind::DestinationGroup))
        );
    }

    #[tokio::test]
    async fn should_reject_update_that_puts_a_destination_inside_a_plan_source() {
        let fixture = Fixture::new();
        let source_group = fixture
            .store_source_group(100, "Home", &["/home/anna"])
            .await;
        let destination_group = fixture
            .store_destination_group(200, "NAS", &["/mnt/nas"])
            .await;
        fixture
            .store_plan(300, "Daily", source_group, destination_group)
            .await;

        let result = fixture
            .configuration
            .update_destination_group(
                destination_group,
                name("NAS"),
                local_folders(&["/home/anna/backups"]),
            )
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::DestinationInsideSource(
                DestinationInsideSource {
                    destination: absolute_paths(&["/home/anna/backups"]).remove(0),
                    source_folder: absolute_paths(&["/home/anna"]).remove(0),
                }
            ))
        );
        let stored = fixture
            .ports
            .destination_groups
            .find(destination_group)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.destinations(), local_folders(&["/mnt/nas"]));
    }

    #[tokio::test]
    async fn should_delete_unused_destination_group() {
        let fixture = Fixture::new();
        let id = fixture
            .store_destination_group(200, "NAS", &["/mnt/nas"])
            .await;

        fixture
            .configuration
            .delete_destination_group(id)
            .await
            .unwrap();

        assert_eq!(
            fixture.ports.destination_groups.find(id).await.unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn should_refuse_to_delete_destination_group_used_by_plans() {
        let fixture = Fixture::new();
        let source_group = fixture
            .store_source_group(100, "Home", &["/home/anna"])
            .await;
        let destination_group = fixture
            .store_destination_group(200, "NAS", &["/mnt/nas"])
            .await;
        fixture
            .store_plan(300, "Weekly", source_group, destination_group)
            .await;
        fixture
            .store_plan(301, "Daily", source_group, destination_group)
            .await;

        let result = fixture
            .configuration
            .delete_destination_group(destination_group)
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::InUse {
                plan_names: vec![name("Daily"), name("Weekly")]
            })
        );
    }
}
