//! Use cases for backup plans.

use domain::configuration::backup_plan::{BackupPlan, check_destinations_outside_sources};
use domain::configuration::destination_group::DestinationGroup;
use domain::configuration::retention_policy::RetentionPolicy;
use domain::configuration::schedule::Schedule;
use domain::configuration::source_group::SourceGroup;
use domain::ids::{BackupPlanId, DestinationGroupId, SourceGroupId};
use domain::name::Name;

use super::{Configuration, ConfigurationError, names_match};
use crate::ports::id_generator::IdGenerator;
use crate::ports::repository::Repository;
use crate::use_cases::EntityKind;

/// Everything the user chooses for a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanSettings {
    /// The plan's name.
    pub name: Name,
    /// What is backed up.
    pub source_group_id: SourceGroupId,
    /// Where it is backed up to.
    pub destination_group_id: DestinationGroupId,
    /// When it runs automatically. `None` for manual and USB runs only.
    pub schedule: Option<Schedule>,
    /// How many versions are kept.
    pub retention_policy: RetentionPolicy,
}

impl<S, D, P, I> Configuration<S, D, P, I>
where
    S: Repository<SourceGroup>,
    D: Repository<DestinationGroup>,
    P: Repository<BackupPlan>,
    I: IdGenerator,
{
    /// Creates an enabled plan after checking its groups exist and fit together.
    pub async fn create_plan(
        &self,
        settings: PlanSettings,
    ) -> Result<BackupPlanId, ConfigurationError> {
        self.ensure_plan_name_is_free(&settings.name, None).await?;
        self.check_groups_fit_together(&settings).await?;
        let id = BackupPlanId::from_uuid(self.id_generator.new_uuid());
        let plan = BackupPlan::new(
            id,
            settings.name,
            settings.source_group_id,
            settings.destination_group_id,
            settings.schedule,
            settings.retention_policy,
        );
        self.plans.save(&plan).await?;
        Ok(id)
    }

    /// Replaces a plan's settings after the same checks as on creation.
    pub async fn update_plan(
        &self,
        id: BackupPlanId,
        settings: PlanSettings,
    ) -> Result<(), ConfigurationError> {
        let mut plan = self.find_plan(id).await?;
        self.ensure_plan_name_is_free(&settings.name, Some(id))
            .await?;
        self.check_groups_fit_together(&settings).await?;
        plan.rename(settings.name);
        plan.change_source_group(settings.source_group_id);
        plan.change_destination_group(settings.destination_group_id);
        plan.change_schedule(settings.schedule);
        plan.change_retention_policy(settings.retention_policy);
        self.plans.save(&plan).await?;
        Ok(())
    }

    /// Deletes a plan. Its history is kept.
    pub async fn delete_plan(&self, id: BackupPlanId) -> Result<(), ConfigurationError> {
        self.plans.delete(id).await?;
        Ok(())
    }

    /// Lets schedules and USB triggers start the plan, or stops them from doing so.
    pub async fn set_plan_enabled(
        &self,
        id: BackupPlanId,
        is_enabled: bool,
    ) -> Result<(), ConfigurationError> {
        let mut plan = self.find_plan(id).await?;
        if is_enabled {
            plan.enable();
        } else {
            plan.disable();
        }
        self.plans.save(&plan).await?;
        Ok(())
    }

    async fn find_plan(&self, id: BackupPlanId) -> Result<BackupPlan, ConfigurationError> {
        self.plans
            .find(id)
            .await?
            .ok_or(ConfigurationError::NotFound(EntityKind::Plan))
    }

    async fn check_groups_fit_together(
        &self,
        settings: &PlanSettings,
    ) -> Result<(), ConfigurationError> {
        let source_group = self
            .source_groups
            .find(settings.source_group_id)
            .await?
            .ok_or(ConfigurationError::NotFound(EntityKind::SourceGroup))?;
        let destination_group = self
            .destination_groups
            .find(settings.destination_group_id)
            .await?
            .ok_or(ConfigurationError::NotFound(EntityKind::DestinationGroup))?;
        check_destinations_outside_sources(&source_group, &destination_group)?;
        Ok(())
    }

    async fn ensure_plan_name_is_free(
        &self,
        name: &Name,
        except: Option<BackupPlanId>,
    ) -> Result<(), ConfigurationError> {
        let is_taken = !self
            .plans_matching(|plan| Some(plan.id()) != except && names_match(plan.name(), name))
            .await?
            .is_empty();
        if is_taken {
            return Err(ConfigurationError::NameTaken(name.clone()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU8;

    use domain::configuration::backup_plan::DestinationInsideSource;
    use jiff::civil::time;
    use uuid::Uuid;

    use super::*;
    use crate::use_cases::configuration::test_support::{
        Fixture, absolute_paths, destination_group_id, name, source_group_id,
    };

    fn plan_id(number: u128) -> BackupPlanId {
        BackupPlanId::from_uuid(Uuid::from_u128(number))
    }

    fn settings(
        plan_name: &str,
        source_group_id: SourceGroupId,
        destination_group_id: DestinationGroupId,
    ) -> PlanSettings {
        PlanSettings {
            name: name(plan_name),
            source_group_id,
            destination_group_id,
            schedule: Some(Schedule::Daily {
                time_of_day: time(8, 0, 0, 0),
            }),
            retention_policy: RetentionPolicy::new(NonZeroU8::new(5).unwrap()),
        }
    }

    async fn fixture_with_groups() -> (Fixture, SourceGroupId, DestinationGroupId) {
        let fixture = Fixture::new();
        let source_group = fixture
            .store_source_group(100, "Home", &["/home/anna"])
            .await;
        let destination_group = fixture
            .store_destination_group(200, "NAS", &["/mnt/nas"])
            .await;
        (fixture, source_group, destination_group)
    }

    #[tokio::test]
    async fn should_create_and_store_enabled_plan() {
        let (fixture, source_group, destination_group) = fixture_with_groups().await;

        let id = fixture
            .configuration
            .create_plan(settings("Daily", source_group, destination_group))
            .await
            .unwrap();

        let stored = fixture.plans.find(id).await.unwrap().unwrap();
        assert_eq!(id, plan_id(1));
        assert_eq!(stored.name(), &name("Daily"));
        assert_eq!(stored.source_group_id(), source_group);
        assert_eq!(stored.destination_group_id(), destination_group);
        assert_eq!(stored.retention_policy().versions_to_keep().get(), 5);
        assert!(stored.schedule().is_some());
        assert!(stored.is_enabled());
    }

    #[tokio::test]
    async fn should_reject_plan_name_taken_regardless_of_case() {
        let (fixture, source_group, destination_group) = fixture_with_groups().await;
        fixture
            .store_plan(300, "Daily", source_group, destination_group)
            .await;

        let result = fixture
            .configuration
            .create_plan(settings("DAILY", source_group, destination_group))
            .await;

        assert_eq!(result, Err(ConfigurationError::NameTaken(name("DAILY"))));
    }

    #[tokio::test]
    async fn should_reject_plan_with_unknown_source_group() {
        let (fixture, _, destination_group) = fixture_with_groups().await;

        let result = fixture
            .configuration
            .create_plan(settings("Daily", source_group_id(999), destination_group))
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::NotFound(EntityKind::SourceGroup))
        );
    }

    #[tokio::test]
    async fn should_reject_plan_with_unknown_destination_group() {
        let (fixture, source_group, _) = fixture_with_groups().await;

        let result = fixture
            .configuration
            .create_plan(settings("Daily", source_group, destination_group_id(999)))
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::NotFound(EntityKind::DestinationGroup))
        );
    }

    #[tokio::test]
    async fn should_reject_plan_writing_into_its_own_source() {
        let (fixture, source_group, _) = fixture_with_groups().await;
        let inside_home = fixture
            .store_destination_group(201, "Inside home", &["/home/anna/backups"])
            .await;

        let result = fixture
            .configuration
            .create_plan(settings("Daily", source_group, inside_home))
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
        assert!(fixture.plans.list().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn should_update_plan_settings() {
        let (fixture, source_group, destination_group) = fixture_with_groups().await;
        let other_destination = fixture
            .store_destination_group(201, "USB", &["/media/usb"])
            .await;
        let id = fixture
            .store_plan(300, "Daily", source_group, destination_group)
            .await;

        fixture
            .configuration
            .update_plan(id, settings("Nightly", source_group, other_destination))
            .await
            .unwrap();

        let stored = fixture.plans.find(id).await.unwrap().unwrap();
        assert_eq!(stored.name(), &name("Nightly"));
        assert_eq!(stored.destination_group_id(), other_destination);
        assert_eq!(stored.retention_policy().versions_to_keep().get(), 5);
        assert!(stored.schedule().is_some());
    }

    #[tokio::test]
    async fn should_reject_updating_unknown_plan() {
        let (fixture, source_group, destination_group) = fixture_with_groups().await;

        let result = fixture
            .configuration
            .update_plan(
                plan_id(999),
                settings("Daily", source_group, destination_group),
            )
            .await;

        assert_eq!(result, Err(ConfigurationError::NotFound(EntityKind::Plan)));
    }

    #[tokio::test]
    async fn should_delete_plan() {
        let (fixture, source_group, destination_group) = fixture_with_groups().await;
        let id = fixture
            .store_plan(300, "Daily", source_group, destination_group)
            .await;

        fixture.configuration.delete_plan(id).await.unwrap();

        assert_eq!(fixture.plans.find(id).await.unwrap(), None);
    }

    #[tokio::test]
    async fn should_disable_and_enable_plan() {
        let (fixture, source_group, destination_group) = fixture_with_groups().await;
        let id = fixture
            .store_plan(300, "Daily", source_group, destination_group)
            .await;

        fixture
            .configuration
            .set_plan_enabled(id, false)
            .await
            .unwrap();
        let disabled = fixture.plans.find(id).await.unwrap().unwrap();
        fixture
            .configuration
            .set_plan_enabled(id, true)
            .await
            .unwrap();
        let enabled = fixture.plans.find(id).await.unwrap().unwrap();

        assert!(!disabled.is_enabled());
        assert!(enabled.is_enabled());
    }
}
