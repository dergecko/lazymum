//! Creating a plan together with its own source and destination group, as the new-plan wizard does.

use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_plan::{BackupPlan, check_destinations_outside_sources};
use domain::configuration::destination_group::{Destination, DestinationGroup};
use domain::configuration::retention_policy::RetentionPolicy;
use domain::configuration::schedule::Schedule;
use domain::configuration::source_group::SourceGroup;
use domain::ids::{BackupPlanId, DestinationGroupId, SourceGroupId};
use domain::name::{MAXIMUM_NAME_LENGTH, Name};

use super::{Configuration, ConfigurationError, Named, ensure_name_is_free};
use crate::ports::Ports;
use crate::ports::id_generator::IdGenerator;
use crate::ports::repository::{Aggregate, Repository};

/// Everything the user chooses for a plan whose groups are created with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPlan {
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
}

impl<P: Ports> Configuration<P> {
    /// Creates the plan with a new source and destination group, or nothing at all when anything fails.
    pub async fn create_plan_with_new_groups(
        &self,
        new_plan: NewPlan,
    ) -> Result<BackupPlanId, ConfigurationError> {
        ensure_name_is_free(self.ports.plans(), &new_plan.name, None).await?;
        let source_group = SourceGroup::new(
            SourceGroupId::from_uuid(self.ports.id_generator().new_uuid()),
            free_group_name(self.ports.source_groups(), &new_plan.name, "folders").await?,
            new_plan.source_folders,
        )?;
        let destination_group = DestinationGroup::new(
            DestinationGroupId::from_uuid(self.ports.id_generator().new_uuid()),
            free_group_name(
                self.ports.destination_groups(),
                &new_plan.name,
                "destinations",
            )
            .await?,
            new_plan.destinations,
        )?;
        check_destinations_outside_sources(&source_group, &destination_group)?;
        let plan = BackupPlan::new(
            BackupPlanId::from_uuid(self.ports.id_generator().new_uuid()),
            new_plan.name,
            source_group.id(),
            destination_group.id(),
            new_plan.schedule,
            new_plan.retention_policy,
        );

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
}

/// Highest number appended to a taken group name before giving up.
const HIGHEST_GROUP_NUMBER: u32 = 999;

/// `<plan> (<kind>)`, numbered when taken. Deleting a plan keeps its groups, so old names linger.
async fn free_group_name<T: Aggregate + Named>(
    repository: &impl Repository<T>,
    plan_name: &Name,
    kind: &str,
) -> Result<Name, ConfigurationError> {
    let taken: Vec<String> = repository
        .list()
        .await?
        .iter()
        .map(|group| group.name().as_str().to_lowercase())
        .collect();
    let suffix = format!(" ({kind})");
    let room_for_number = format!(" {HIGHEST_GROUP_NUMBER}").len();
    let shortened: String = plan_name
        .as_str()
        .chars()
        .take(MAXIMUM_NAME_LENGTH - suffix.len() - room_for_number)
        .collect();
    let base = format!("{}{suffix}", shortened.trim_end());
    let candidates = std::iter::once(base.clone())
        .chain((2..=HIGHEST_GROUP_NUMBER).map(|number| format!("{base} {number}")));
    for candidate in candidates {
        if !taken.contains(&candidate.to_lowercase()) {
            return Ok(Name::new(&candidate)
                .expect("a shortened plan name with suffix and number is a valid name"));
        }
    }
    Err(ConfigurationError::NameTaken(Name::new(&base).expect(
        "a shortened plan name with suffix is a valid name",
    )))
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU8;

    use domain::configuration::backup_plan::DestinationInsideSource;
    use domain::configuration::source_group::SourceGroupError;
    use jiff::civil::time;

    use super::*;
    use crate::ports::repository::RepositoryError;
    use crate::use_cases::configuration::test_support::{Fixture, absolute_paths, name};

    fn new_plan(plan_name: &str, sources: &[&str], destinations: &[&str]) -> NewPlan {
        NewPlan {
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
        let destination_group = fixture
            .ports
            .destination_groups
            .find(plan.destination_group_id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(plan.name(), &name("Photos"));
        assert!(plan.schedule().is_some());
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
}
