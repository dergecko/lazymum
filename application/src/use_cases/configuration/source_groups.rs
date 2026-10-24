//! Use cases for source groups.

use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_plan::{BackupPlan, check_destinations_outside_sources};
use domain::configuration::destination_group::DestinationGroup;
use domain::configuration::source_group::SourceGroup;
use domain::ids::SourceGroupId;
use domain::name::Name;

use super::{Configuration, ConfigurationError, names_match};
use crate::ports::id_generator::IdGenerator;
use crate::ports::repository::Repository;
use crate::use_cases::EntityKind;

impl<S, D, P, I> Configuration<S, D, P, I>
where
    S: Repository<SourceGroup>,
    D: Repository<DestinationGroup>,
    P: Repository<BackupPlan>,
    I: IdGenerator,
{
    /// Creates a source group with a name no other source group has.
    pub async fn create_source_group(
        &self,
        name: Name,
        source_folders: Vec<AbsolutePath>,
    ) -> Result<SourceGroupId, ConfigurationError> {
        self.ensure_source_group_name_is_free(&name, None).await?;
        let id = SourceGroupId::from_uuid(self.id_generator.new_uuid());
        let group = SourceGroup::new(id, name, source_folders)?;
        self.source_groups.save(&group).await?;
        Ok(id)
    }

    /// Renames a source group and replaces its folders, re-checking every plan that uses it.
    pub async fn update_source_group(
        &self,
        id: SourceGroupId,
        name: Name,
        source_folders: Vec<AbsolutePath>,
    ) -> Result<(), ConfigurationError> {
        let mut group = self
            .source_groups
            .find(id)
            .await?
            .ok_or(ConfigurationError::NotFound(EntityKind::SourceGroup))?;
        self.ensure_source_group_name_is_free(&name, Some(id))
            .await?;
        group.rename(name);
        group.replace_source_folders(source_folders)?;
        for plan in self
            .plans_matching(|plan| plan.source_group_id() == id)
            .await?
        {
            if let Some(destination_group) = self
                .destination_groups
                .find(plan.destination_group_id())
                .await?
            {
                check_destinations_outside_sources(&group, &destination_group)?;
            }
        }
        self.source_groups.save(&group).await?;
        Ok(())
    }

    /// Deletes a source group no plan uses.
    pub async fn delete_source_group(&self, id: SourceGroupId) -> Result<(), ConfigurationError> {
        let using_plans = self
            .plans_matching(|plan| plan.source_group_id() == id)
            .await?;
        if !using_plans.is_empty() {
            return Err(ConfigurationError::in_use_by(&using_plans));
        }
        self.source_groups.delete(id).await?;
        Ok(())
    }

    async fn ensure_source_group_name_is_free(
        &self,
        name: &Name,
        except: Option<SourceGroupId>,
    ) -> Result<(), ConfigurationError> {
        let is_taken = self
            .source_groups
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
    use domain::configuration::source_group::SourceGroupError;
    use uuid::Uuid;

    use super::*;
    use crate::use_cases::configuration::test_support::{
        Fixture, absolute_paths, name, source_group_id,
    };

    #[tokio::test]
    async fn should_create_and_store_source_group() {
        let fixture = Fixture::new();

        let id = fixture
            .configuration
            .create_source_group(name("Photos"), absolute_paths(&["/home/anna/photos"]))
            .await
            .unwrap();

        let stored = fixture.source_groups.find(id).await.unwrap().unwrap();
        assert_eq!(id, SourceGroupId::from_uuid(Uuid::from_u128(1)));
        assert_eq!(stored.name(), &name("Photos"));
        assert_eq!(
            stored.source_folders(),
            absolute_paths(&["/home/anna/photos"])
        );
    }

    #[tokio::test]
    async fn should_reject_source_group_name_taken_regardless_of_case() {
        let fixture = Fixture::new();
        fixture
            .store_source_group(100, "Photos", &["/home/anna/photos"])
            .await;

        let result = fixture
            .configuration
            .create_source_group(name("photos"), absolute_paths(&["/home/anna/pictures"]))
            .await;

        assert_eq!(result, Err(ConfigurationError::NameTaken(name("photos"))));
    }

    #[tokio::test]
    async fn should_reject_invalid_source_folders() {
        let fixture = Fixture::new();

        let result = fixture
            .configuration
            .create_source_group(name("Photos"), Vec::new())
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::InvalidSourceGroup(
                SourceGroupError::NoSourceFolders
            ))
        );
        assert!(fixture.source_groups.list().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn should_update_name_and_folders() {
        let fixture = Fixture::new();
        let id = fixture
            .store_source_group(100, "Photos", &["/home/anna/photos"])
            .await;

        fixture
            .configuration
            .update_source_group(
                id,
                name("Pictures"),
                absolute_paths(&["/home/anna/pictures"]),
            )
            .await
            .unwrap();

        let stored = fixture.source_groups.find(id).await.unwrap().unwrap();
        assert_eq!(stored.name(), &name("Pictures"));
        assert_eq!(
            stored.source_folders(),
            absolute_paths(&["/home/anna/pictures"])
        );
    }

    #[tokio::test]
    async fn should_allow_keeping_the_own_name_when_updating() {
        let fixture = Fixture::new();
        let id = fixture
            .store_source_group(100, "Photos", &["/home/anna/photos"])
            .await;

        let result = fixture
            .configuration
            .update_source_group(id, name("photos"), absolute_paths(&["/home/anna/photos"]))
            .await;

        assert_eq!(result, Ok(()));
    }

    #[tokio::test]
    async fn should_reject_updating_unknown_source_group() {
        let fixture = Fixture::new();

        let result = fixture
            .configuration
            .update_source_group(
                source_group_id(100),
                name("Photos"),
                absolute_paths(&["/home/anna"]),
            )
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::NotFound(EntityKind::SourceGroup))
        );
    }

    #[tokio::test]
    async fn should_reject_update_that_puts_a_plan_destination_inside_a_source() {
        let fixture = Fixture::new();
        let source_group = fixture
            .store_source_group(100, "Photos", &["/home/anna/photos"])
            .await;
        let destination_group = fixture
            .store_destination_group(200, "Backups", &["/home/anna/backups"])
            .await;
        fixture
            .store_plan(300, "Daily", source_group, destination_group)
            .await;

        let result = fixture
            .configuration
            .update_source_group(
                source_group,
                name("Photos"),
                absolute_paths(&["/home/anna"]),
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
            .source_groups
            .find(source_group)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            stored.source_folders(),
            absolute_paths(&["/home/anna/photos"])
        );
    }

    #[tokio::test]
    async fn should_delete_unused_source_group() {
        let fixture = Fixture::new();
        let id = fixture
            .store_source_group(100, "Photos", &["/home/anna/photos"])
            .await;

        fixture.configuration.delete_source_group(id).await.unwrap();

        assert_eq!(fixture.source_groups.find(id).await.unwrap(), None);
    }

    #[tokio::test]
    async fn should_refuse_to_delete_source_group_used_by_plans() {
        let fixture = Fixture::new();
        let source_group = fixture
            .store_source_group(100, "Photos", &["/home/anna/photos"])
            .await;
        let destination_group = fixture
            .store_destination_group(200, "Backups", &["/mnt/nas"])
            .await;
        fixture
            .store_plan(300, "Daily", source_group, destination_group)
            .await;

        let result = fixture
            .configuration
            .delete_source_group(source_group)
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::InUse {
                plan_names: vec![name("Daily")]
            })
        );
        assert!(
            fixture
                .source_groups
                .find(source_group)
                .await
                .unwrap()
                .is_some()
        );
    }
}
