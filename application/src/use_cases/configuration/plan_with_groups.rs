//! A plan together with its own source and destination group, created or changed as one.

use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_plan::{
    BackupPlan, UsbTriggerMode, check_destinations_outside_sources,
};
use domain::configuration::destination_group::{Destination, DestinationGroup};
use domain::configuration::retention_policy::RetentionPolicy;
use domain::configuration::schedule::Schedule;
use domain::configuration::source_group::SourceGroup;
use domain::ids::{BackupPlanId, DestinationGroupId, SourceGroupId};
use domain::name::{EveryNumberTaken, Name};

use super::{Configuration, ConfigurationError, Named, ensure_name_is_free};
use crate::ports::Ports;
use crate::ports::id_generator::IdGenerator;
use crate::ports::repository::{Aggregate, Repository};
use crate::use_cases::{EntityKind, find_existing};

/// Everything the user chooses for a plan together with its own source and destination group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanWithGroups {
    /// The plan's name.
    pub name: Name,
    /// The folders to back up.
    pub source_folders: Vec<AbsolutePath>,
    /// Where to back them up to.
    pub destinations: Vec<Destination>,
    /// When it runs automatically. `None` for manual and USB runs only.
    pub schedule: Option<Schedule>,
    /// How many versions are kept.
    pub retention_policy: RetentionPolicy,
    /// What happens when one of its USB drives is plugged in.
    pub usb_trigger_mode: UsbTriggerMode,
    /// Appended to the plan name to name its source group, e.g. " (folders)" in the user's language.
    pub source_group_suffix: String,
    /// Appended to the plan name to name its destination group.
    pub destination_group_suffix: String,
}

impl<P: Ports> Configuration<P> {
    /// Creates the plan with a new source and destination group, or nothing at all when anything fails.
    pub async fn create_plan_with_new_groups(
        &self,
        new_plan: PlanWithGroups,
    ) -> Result<BackupPlanId, ConfigurationError> {
        ensure_name_is_free(self.ports.plans(), &new_plan.name, None).await?;
        let source_group = SourceGroup::new(
            SourceGroupId::from_uuid(self.ports.id_generator().new_uuid()),
            free_group_name(
                self.ports.source_groups(),
                &new_plan.name,
                &new_plan.source_group_suffix,
                None,
            )
            .await?,
            new_plan.source_folders,
        )?;
        let destination_group = DestinationGroup::new(
            DestinationGroupId::from_uuid(self.ports.id_generator().new_uuid()),
            free_group_name(
                self.ports.destination_groups(),
                &new_plan.name,
                &new_plan.destination_group_suffix,
                None,
            )
            .await?,
            new_plan.destinations,
        )?;
        check_destinations_outside_sources(&source_group, &destination_group)?;
        let mut plan = BackupPlan::new(
            BackupPlanId::from_uuid(self.ports.id_generator().new_uuid()),
            new_plan.name,
            source_group.id(),
            destination_group.id(),
            new_plan.schedule,
            new_plan.retention_policy,
        );
        plan.change_usb_trigger_mode(new_plan.usb_trigger_mode);

        // Everything is valid now. Only the storage can still fail, and then nothing may remain.
        self.ports.source_groups().save(&source_group).await?;
        if let Err(error) = self
            .ports
            .destination_groups()
            .save(&destination_group)
            .await
        {
            let _ = self.ports.source_groups().delete(source_group.id()).await;
            return Err(error.into());
        }
        if let Err(error) = self.ports.plans().save(&plan).await {
            let _ = self
                .ports
                .destination_groups()
                .delete(destination_group.id())
                .await;
            let _ = self.ports.source_groups().delete(source_group.id()).await;
            return Err(error.into());
        }
        Ok(plan.id())
    }

    /// Changes the plan and its source and destination group as one, or nothing at all when anything fails.
    ///
    /// Groups only this plan uses are renamed after it. Groups shared with other plans keep their
    /// names, and those plans are checked with the changed groups too.
    pub async fn edit_plan_with_groups(
        &self,
        id: BackupPlanId,
        edited: PlanWithGroups,
    ) -> Result<(), ConfigurationError> {
        let previous_plan = find_existing(self.ports.plans(), id, EntityKind::Plan).await?;
        ensure_name_is_free(self.ports.plans(), &edited.name, Some(id)).await?;
        let previous_source_group = find_existing(
            self.ports.source_groups(),
            previous_plan.source_group_id(),
            EntityKind::SourceGroup,
        )
        .await?;
        let previous_destination_group = find_existing(
            self.ports.destination_groups(),
            previous_plan.destination_group_id(),
            EntityKind::DestinationGroup,
        )
        .await?;
        let other_plans = self.plans_matching(|plan| plan.id() != id).await?;
        let shares_source_group =
            |plan: &BackupPlan| plan.source_group_id() == previous_source_group.id();
        let shares_destination_group =
            |plan: &BackupPlan| plan.destination_group_id() == previous_destination_group.id();

        let mut source_group = previous_source_group.clone();
        if !other_plans.iter().any(shares_source_group) {
            source_group.rename(
                free_group_name(
                    self.ports.source_groups(),
                    &edited.name,
                    &edited.source_group_suffix,
                    Some(source_group.id()),
                )
                .await?,
            );
        }
        source_group.replace_source_folders(edited.source_folders)?;
        let mut destination_group = previous_destination_group.clone();
        if !other_plans.iter().any(shares_destination_group) {
            destination_group.rename(
                free_group_name(
                    self.ports.destination_groups(),
                    &edited.name,
                    &edited.destination_group_suffix,
                    Some(destination_group.id()),
                )
                .await?,
            );
        }
        destination_group.replace_destinations(edited.destinations)?;
        check_destinations_outside_sources(&source_group, &destination_group)?;
        for other_plan in &other_plans {
            if shares_source_group(other_plan) {
                let other_destination_group = find_existing(
                    self.ports.destination_groups(),
                    other_plan.destination_group_id(),
                    EntityKind::DestinationGroup,
                )
                .await?;
                let other_destination_group = if shares_destination_group(other_plan) {
                    &destination_group
                } else {
                    &other_destination_group
                };
                check_destinations_outside_sources(&source_group, other_destination_group)?;
            } else if shares_destination_group(other_plan) {
                let other_source_group = find_existing(
                    self.ports.source_groups(),
                    other_plan.source_group_id(),
                    EntityKind::SourceGroup,
                )
                .await?;
                check_destinations_outside_sources(&other_source_group, &destination_group)?;
            }
        }
        let mut plan = previous_plan;
        plan.rename(edited.name);
        plan.change_schedule(edited.schedule);
        plan.change_retention_policy(edited.retention_policy);
        plan.change_usb_trigger_mode(edited.usb_trigger_mode);

        // Everything is valid now. Only the storage can still fail, and then the old versions return.
        self.ports.source_groups().save(&source_group).await?;
        if let Err(error) = self
            .ports
            .destination_groups()
            .save(&destination_group)
            .await
        {
            let _ = self
                .ports
                .source_groups()
                .save(&previous_source_group)
                .await;
            return Err(error.into());
        }
        if let Err(error) = self.ports.plans().save(&plan).await {
            let _ = self
                .ports
                .destination_groups()
                .save(&previous_destination_group)
                .await;
            let _ = self
                .ports
                .source_groups()
                .save(&previous_source_group)
                .await;
            return Err(error.into());
        }
        Ok(())
    }
}

/// `<plan><suffix>`, numbered when taken by a group other than `except`.
///
/// Deleting a plan keeps its groups, so old names linger.
async fn free_group_name<T: Aggregate + Named>(
    repository: &impl Repository<T>,
    plan_name: &Name,
    suffix: &str,
    except: Option<T::Id>,
) -> Result<Name, ConfigurationError> {
    let taken: Vec<Name> = repository
        .list()
        .await?
        .iter()
        .filter(|group| Some(group.id()) != except)
        .map(|group| group.name().clone())
        .collect();
    plan_name
        .with_free_number(suffix, &taken)
        .map_err(|EveryNumberTaken(name)| ConfigurationError::NameTaken(name))
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU8;

    use domain::configuration::backup_plan::DestinationInsideSource;
    use domain::configuration::source_group::SourceGroupError;
    use domain::name::MAXIMUM_NAME_LENGTH;
    use jiff::civil::time;

    use super::*;
    use crate::ports::repository::RepositoryError;
    use crate::use_cases::configuration::test_support::{Fixture, absolute_paths, name};

    fn new_plan(plan_name: &str, sources: &[&str], destinations: &[&str]) -> PlanWithGroups {
        PlanWithGroups {
            name: name(plan_name),
            source_folders: absolute_paths(sources),
            destinations: absolute_paths(destinations)
                .into_iter()
                .map(|path| Destination::LocalFolder { path })
                .collect(),
            schedule: Some(Schedule::Daily {
                time_of_day: time(8, 0, 0, 0),
            }),
            retention_policy: RetentionPolicy::new(NonZeroU8::new(3).unwrap()),
            usb_trigger_mode: UsbTriggerMode::StartAtOnce,
            source_group_suffix: " (folders)".to_string(),
            destination_group_suffix: " (destinations)".to_string(),
        }
    }

    async fn stored_counts(fixture: &Fixture) -> (usize, usize, usize) {
        (
            fixture.ports.source_groups.list().await.unwrap().len(),
            fixture.ports.destination_groups.list().await.unwrap().len(),
            fixture.ports.plans.list().await.unwrap().len(),
        )
    }

    #[tokio::test]
    async fn should_create_the_plan_with_its_own_groups() {
        let fixture = Fixture::new();

        let new_plan = PlanWithGroups {
            usb_trigger_mode: UsbTriggerMode::AskFirst,
            ..new_plan("Photos", &["/home/anna/photos"], &["/mnt/nas"])
        };

        let plan_id = fixture
            .configuration
            .create_plan_with_new_groups(new_plan)
            .await
            .unwrap();

        let plan = fixture.ports.plans.find(plan_id).await.unwrap().unwrap();
        let source_group = fixture
            .ports
            .source_groups
            .find(plan.source_group_id())
            .await
            .unwrap()
            .unwrap();
        let destination_group = fixture
            .ports
            .destination_groups
            .find(plan.destination_group_id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(plan.name(), &name("Photos"));
        assert!(plan.schedule().is_some());
        assert_eq!(plan.usb_trigger_mode(), UsbTriggerMode::AskFirst);
        assert_eq!(source_group.name(), &name("Photos (folders)"));
        assert_eq!(
            source_group.source_folders(),
            absolute_paths(&["/home/anna/photos"])
        );
        assert_eq!(destination_group.name(), &name("Photos (destinations)"));
        assert_eq!(destination_group.destinations().len(), 1);
    }

    #[tokio::test]
    async fn should_number_group_names_that_are_already_taken() {
        let fixture = Fixture::new();
        fixture
            .store_source_group(100, "Photos (folders)", &["/home/anna/old"])
            .await;
        fixture
            .store_source_group(101, "Photos (folders) 2", &["/home/anna/older"])
            .await;

        let plan_id = fixture
            .configuration
            .create_plan_with_new_groups(new_plan("Photos", &["/home/anna/photos"], &["/mnt/nas"]))
            .await
            .unwrap();

        let plan = fixture.ports.plans.find(plan_id).await.unwrap().unwrap();
        let source_group = fixture
            .ports
            .source_groups
            .find(plan.source_group_id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(source_group.name(), &name("Photos (folders) 3"));
    }

    #[tokio::test]
    async fn should_shorten_long_plan_names_to_fit_into_group_names() {
        let fixture = Fixture::new();
        let long_name = "x".repeat(MAXIMUM_NAME_LENGTH);

        let result = fixture
            .configuration
            .create_plan_with_new_groups(new_plan(&long_name, &["/home/anna"], &["/mnt/nas"]))
            .await;

        assert!(result.is_ok(), "{result:?}");
    }

    #[tokio::test]
    async fn should_create_nothing_when_the_plan_name_is_taken() {
        let fixture = Fixture::new();
        let source_group = fixture
            .store_source_group(100, "Home", &["/home/anna"])
            .await;
        let destination_group = fixture
            .store_destination_group(200, "NAS", &["/mnt/nas"])
            .await;
        fixture
            .store_plan(300, "Photos", source_group, destination_group)
            .await;

        let result = fixture
            .configuration
            .create_plan_with_new_groups(new_plan("photos", &["/home/anna/photos"], &["/mnt/nas"]))
            .await;

        assert_eq!(result, Err(ConfigurationError::NameTaken(name("photos"))));
        assert_eq!(stored_counts(&fixture).await, (1, 1, 1));
    }

    #[tokio::test]
    async fn should_create_nothing_when_the_folders_are_invalid() {
        let fixture = Fixture::new();

        let result = fixture
            .configuration
            .create_plan_with_new_groups(new_plan(
                "Photos",
                &["/home/anna", "/home/anna/photos"],
                &["/mnt/nas"],
            ))
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::InvalidSourceGroup(
                SourceGroupError::NestedSourceFolder {
                    outer: absolute_paths(&["/home/anna"]).remove(0),
                    inner: absolute_paths(&["/home/anna/photos"]).remove(0),
                }
            ))
        );
        assert_eq!(stored_counts(&fixture).await, (0, 0, 0));
    }

    #[tokio::test]
    async fn should_create_nothing_when_a_destination_lies_inside_a_source() {
        let fixture = Fixture::new();

        let result = fixture
            .configuration
            .create_plan_with_new_groups(new_plan("Home", &["/home/anna"], &["/home/anna/backups"]))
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
        assert_eq!(stored_counts(&fixture).await, (0, 0, 0));
    }

    #[tokio::test]
    async fn should_remove_the_new_groups_when_the_plan_can_not_be_saved() {
        let fixture = Fixture::new();
        fixture
            .ports
            .plans
            .fail_next_save(RepositoryError::Unavailable(
                "database is locked".to_string(),
            ));

        let result = fixture
            .configuration
            .create_plan_with_new_groups(new_plan("Photos", &["/home/anna/photos"], &["/mnt/nas"]))
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::Repository(
                RepositoryError::Unavailable("database is locked".to_string())
            ))
        );
        assert_eq!(stored_counts(&fixture).await, (0, 0, 0));
    }

    async fn created_plan(fixture: &Fixture) -> BackupPlanId {
        fixture
            .configuration
            .create_plan_with_new_groups(new_plan("Photos", &["/home/anna/photos"], &["/mnt/nas"]))
            .await
            .unwrap()
    }

    /// The stored plan with the names, folders and destinations of its groups.
    async fn stored(
        fixture: &Fixture,
        plan_id: BackupPlanId,
    ) -> (BackupPlan, SourceGroup, DestinationGroup) {
        let plan = fixture.ports.plans.find(plan_id).await.unwrap().unwrap();
        let source_group = fixture
            .ports
            .source_groups
            .find(plan.source_group_id())
            .await
            .unwrap()
            .unwrap();
        let destination_group = fixture
            .ports
            .destination_groups
            .find(plan.destination_group_id())
            .await
            .unwrap()
            .unwrap();
        (plan, source_group, destination_group)
    }

    #[tokio::test]
    async fn should_change_the_plan_and_its_own_groups() {
        let fixture = Fixture::new();
        let plan_id = created_plan(&fixture).await;
        let edited = PlanWithGroups {
            schedule: None,
            retention_policy: RetentionPolicy::new(NonZeroU8::new(7).unwrap()),
            usb_trigger_mode: UsbTriggerMode::AskFirst,
            ..new_plan(
                "Family photos",
                &["/home/anna/photos", "/home/anna/videos"],
                &["/mnt/usb"],
            )
        };

        fixture
            .configuration
            .edit_plan_with_groups(plan_id, edited)
            .await
            .unwrap();

        let (plan, source_group, destination_group) = stored(&fixture, plan_id).await;
        assert_eq!(plan.name(), &name("Family photos"));
        assert_eq!(plan.schedule(), None);
        assert_eq!(plan.retention_policy().versions_to_keep().get(), 7);
        assert_eq!(plan.usb_trigger_mode(), UsbTriggerMode::AskFirst);
        assert_eq!(source_group.name(), &name("Family photos (folders)"));
        assert_eq!(
            source_group.source_folders(),
            absolute_paths(&["/home/anna/photos", "/home/anna/videos"])
        );
        assert_eq!(
            destination_group.name(),
            &name("Family photos (destinations)")
        );
        assert_eq!(
            destination_group.destinations(),
            [Destination::LocalFolder {
                path: absolute_paths(&["/mnt/usb"]).remove(0)
            }]
        );
        assert_eq!(stored_counts(&fixture).await, (1, 1, 1));
    }

    #[tokio::test]
    async fn should_keep_the_group_names_when_the_plan_keeps_its_name() {
        let fixture = Fixture::new();
        let plan_id = created_plan(&fixture).await;

        fixture
            .configuration
            .edit_plan_with_groups(
                plan_id,
                new_plan("Photos", &["/home/anna/pictures"], &["/mnt/nas"]),
            )
            .await
            .unwrap();

        let (_, source_group, destination_group) = stored(&fixture, plan_id).await;
        assert_eq!(source_group.name(), &name("Photos (folders)"));
        assert_eq!(destination_group.name(), &name("Photos (destinations)"));
    }

    #[tokio::test]
    async fn should_keep_the_names_of_groups_another_plan_shares() {
        let fixture = Fixture::new();
        let source_group = fixture
            .store_source_group(100, "Home", &["/home/anna"])
            .await;
        let destination_group = fixture
            .store_destination_group(200, "NAS", &["/mnt/nas"])
            .await;
        let plan_id = fixture
            .store_plan(300, "Daily", source_group, destination_group)
            .await;
        fixture
            .store_plan(301, "Weekly", source_group, destination_group)
            .await;

        fixture
            .configuration
            .edit_plan_with_groups(
                plan_id,
                new_plan("Every day", &["/home/bob"], &["/mnt/usb"]),
            )
            .await
            .unwrap();

        let (plan, source_group, destination_group) = stored(&fixture, plan_id).await;
        assert_eq!(plan.name(), &name("Every day"));
        assert_eq!(source_group.name(), &name("Home"));
        assert_eq!(
            source_group.source_folders(),
            absolute_paths(&["/home/bob"])
        );
        assert_eq!(destination_group.name(), &name("NAS"));
    }

    #[tokio::test]
    async fn should_check_the_other_plans_sharing_a_group() {
        let fixture = Fixture::new();
        let source_group = fixture
            .store_source_group(100, "Home", &["/home/anna/photos"])
            .await;
        let destination_group = fixture
            .store_destination_group(200, "NAS", &["/mnt/nas"])
            .await;
        let other_destination_group = fixture
            .store_destination_group(201, "Local", &["/home/anna/backups"])
            .await;
        let plan_id = fixture
            .store_plan(300, "Daily", source_group, destination_group)
            .await;
        fixture
            .store_plan(301, "Local copy", source_group, other_destination_group)
            .await;

        let result = fixture
            .configuration
            .edit_plan_with_groups(plan_id, new_plan("Daily", &["/home/anna"], &["/mnt/nas"]))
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
        let (_, source_group, _) = stored(&fixture, plan_id).await;
        assert_eq!(
            source_group.source_folders(),
            absolute_paths(&["/home/anna/photos"])
        );
    }

    #[tokio::test]
    async fn should_change_nothing_when_a_destination_lies_inside_a_source() {
        let fixture = Fixture::new();
        let plan_id = created_plan(&fixture).await;
        let before = stored(&fixture, plan_id).await;

        let result = fixture
            .configuration
            .edit_plan_with_groups(
                plan_id,
                new_plan("Home", &["/home/anna"], &["/home/anna/backups"]),
            )
            .await;

        assert!(matches!(
            result,
            Err(ConfigurationError::DestinationInsideSource(_))
        ));
        assert_eq!(stored(&fixture, plan_id).await, before);
    }

    #[tokio::test]
    async fn should_change_nothing_when_another_plan_has_the_name() {
        let fixture = Fixture::new();
        let plan_id = created_plan(&fixture).await;
        fixture
            .configuration
            .create_plan_with_new_groups(new_plan("Music", &["/home/anna/music"], &["/mnt/nas"]))
            .await
            .unwrap();
        let before = stored(&fixture, plan_id).await;

        let result = fixture
            .configuration
            .edit_plan_with_groups(
                plan_id,
                new_plan("music", &["/home/anna/photos"], &["/mnt/nas"]),
            )
            .await;

        assert_eq!(result, Err(ConfigurationError::NameTaken(name("music"))));
        assert_eq!(stored(&fixture, plan_id).await, before);
    }

    #[tokio::test]
    async fn should_put_everything_back_when_the_plan_can_not_be_saved() {
        let fixture = Fixture::new();
        let plan_id = created_plan(&fixture).await;
        let before = stored(&fixture, plan_id).await;
        fixture
            .ports
            .plans
            .fail_next_save(RepositoryError::Unavailable(
                "database is locked".to_string(),
            ));

        let result = fixture
            .configuration
            .edit_plan_with_groups(
                plan_id,
                new_plan("Family photos", &["/home/anna/videos"], &["/mnt/usb"]),
            )
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::Repository(
                RepositoryError::Unavailable("database is locked".to_string())
            ))
        );
        assert_eq!(stored(&fixture, plan_id).await, before);
    }

    #[tokio::test]
    async fn should_refuse_to_edit_a_plan_that_does_not_exist() {
        let fixture = Fixture::new();

        let result = fixture
            .configuration
            .edit_plan_with_groups(
                BackupPlanId::from_uuid(uuid::Uuid::from_u128(999)),
                new_plan("Photos", &["/home/anna/photos"], &["/mnt/nas"]),
            )
            .await;

        assert_eq!(result, Err(ConfigurationError::NotFound(EntityKind::Plan)));
    }
}
