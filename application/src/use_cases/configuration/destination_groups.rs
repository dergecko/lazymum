//! Use cases for destination groups.

use domain::configuration::backup_plan::check_destinations_outside_sources;
use domain::configuration::destination_group::{Destination, DestinationGroup};
use domain::ids::DestinationGroupId;
use domain::name::Name;

use super::{Configuration, ConfigurationError, ensure_name_is_free};
use crate::ports::Ports;
use crate::ports::id_generator::IdGenerator;
use crate::ports::repository::Repository;
use crate::use_cases::{EntityKind, find_existing};

impl<P: Ports> Configuration<P> {
    /// Creates a destination group with a name no other destination group has, in existing places.
    pub async fn create_destination_group(
        &self,
        name: Name,
        destinations: Vec<Destination>,
    ) -> Result<DestinationGroupId, ConfigurationError> {
        ensure_name_is_free(self.ports.destination_groups(), &name, None).await?;
        let id = DestinationGroupId::from_uuid(self.ports.id_generator().new_uuid());
        let group = DestinationGroup::new(id, name, destinations)?;
        // Resolving the folders also refuses places that don't exist.
        self.local_folders_of(&group, &[]).await?;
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
        let mut group = find_existing(
            self.ports.destination_groups(),
            id,
            EntityKind::DestinationGroup,
        )
        .await?;
        ensure_name_is_free(self.ports.destination_groups(), &name, Some(id)).await?;
        group.rename(name);
        group.replace_destinations(destinations)?;
        // Resolving the folders also refuses places that don't exist.
        let local_folders = self.local_folders_of(&group, &[]).await?;
        for plan in self
            .plans_matching(|plan| plan.destination_group_id() == id)
            .await?
        {
            let source_group = find_existing(
                self.ports.source_groups(),
                plan.source_group_id(),
                EntityKind::SourceGroup,
            )
            .await?;
            check_destinations_outside_sources(&source_group, &local_folders)?;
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
}

#[cfg(test)]
mod tests {
    use domain::configuration::backup_plan::DestinationInsideSource;
    use domain::configuration::destination_group::DestinationGroupError;
    use uuid::Uuid;

    use super::*;
    use crate::testing::places::folder_destination;
    use crate::use_cases::configuration::test_support::{
        Fixture, absolute_paths, destination_group_id, name,
    };

    /// Destinations writing into folder places for `folders`, which are stored first.
    async fn local_folders(fixture: &Fixture, folders: &[&str]) -> Vec<Destination> {
        fixture.store_folder_places(folders).await;
        folders
            .iter()
            .map(|folder| folder_destination(folder))
            .collect()
    }

    #[tokio::test]
    async fn should_create_and_store_destination_group() {
        let fixture = Fixture::new();

        let id = fixture
            .configuration
            .create_destination_group(name("NAS"), local_folders(&fixture, &["/mnt/nas"]).await)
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
        assert_eq!(
            stored.destinations(),
            local_folders(&fixture, &["/mnt/nas"]).await
        );
    }

    #[tokio::test]
    async fn should_refuse_a_destination_in_a_place_that_does_not_exist() {
        let fixture = Fixture::new();

        let result = fixture
            .configuration
            .create_destination_group(name("NAS"), vec![folder_destination("/mnt/nas")])
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::NotFound(EntityKind::BackupPlace))
        );
    }

    #[tokio::test]
    async fn should_reject_destination_group_name_taken_regardless_of_case() {
        let fixture = Fixture::new();
        fixture
            .store_destination_group(200, "NAS", &["/mnt/nas"])
            .await;

        let result = fixture
            .configuration
            .create_destination_group(name("nas"), local_folders(&fixture, &["/mnt/other"]).await)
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
            .update_destination_group(
                id,
                name("Server"),
                local_folders(&fixture, &["/mnt/server"]).await,
            )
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
        assert_eq!(
            stored.destinations(),
            local_folders(&fixture, &["/mnt/server"]).await
        );
    }

    #[tokio::test]
    async fn should_reject_updating_unknown_destination_group() {
        let fixture = Fixture::new();

        let result = fixture
            .configuration
            .update_destination_group(
                destination_group_id(200),
                name("NAS"),
                local_folders(&fixture, &["/mnt/nas"]).await,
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
                local_folders(&fixture, &["/home/anna/backups"]).await,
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
        assert_eq!(
            stored.destinations(),
            local_folders(&fixture, &["/mnt/nas"]).await
        );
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
