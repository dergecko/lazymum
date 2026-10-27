//! A plan together with its own source and destination group, created or changed as one.

use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_place::{BackupPlace, PlaceKind};
use domain::configuration::backup_plan::{
    BackupPlan, UsbTriggerMode, check_destinations_outside_sources,
};
use domain::configuration::destination_group::{Destination, DestinationGroup};
use domain::configuration::retention_policy::RetentionPolicy;
use domain::configuration::schedule::Schedule;
use domain::configuration::source_group::SourceGroup;
use domain::ids::{BackupPlaceId, BackupPlanId, DestinationGroupId, SourceGroupId};
use domain::name::{EveryNumberTaken, MAXIMUM_NAME_LENGTH, Name};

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
    pub destinations: Vec<DestinationChoice>,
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

/// Where the user wants a plan to back up to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DestinationChoice {
    /// A stored backup place, or a folder inside it.
    Place(Destination),
    /// A folder picked right now, saved as a backup place with the plan unless one has its path.
    NewFolder(AbsolutePath),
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
        let (destinations, new_places) = self.resolve_choices(new_plan.destinations).await?;
        let destination_group = DestinationGroup::new(
            DestinationGroupId::from_uuid(self.ports.id_generator().new_uuid()),
            free_group_name(
                self.ports.destination_groups(),
                &new_plan.name,
                &new_plan.destination_group_suffix,
                None,
            )
            .await?,
            destinations,
        )?;
        check_destinations_outside_sources(
            &source_group,
            &self
                .local_folders_of(&destination_group, &new_places)
                .await?,
        )?;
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
        self.save_places(&new_places).await?;
        if let Err(error) = self.ports.source_groups().save(&source_group).await {
            self.remove_places(&new_places).await;
            return Err(error.into());
        }
        if let Err(error) = self
            .ports
            .destination_groups()
            .save(&destination_group)
            .await
        {
            let _ = self.ports.source_groups().delete(source_group.id()).await;
            self.remove_places(&new_places).await;
            return Err(error.into());
        }
        if let Err(error) = self.ports.plans().save(&plan).await {
            let _ = self
                .ports
                .destination_groups()
                .delete(destination_group.id())
                .await;
            let _ = self.ports.source_groups().delete(source_group.id()).await;
            self.remove_places(&new_places).await;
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
        let (destinations, new_places) = self.resolve_choices(edited.destinations).await?;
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
        destination_group.replace_destinations(destinations)?;
        let local_folders = self
            .local_folders_of(&destination_group, &new_places)
            .await?;
        check_destinations_outside_sources(&source_group, &local_folders)?;
        for other_plan in &other_plans {
            if shares_source_group(other_plan) {
                let other_local_folders = if shares_destination_group(other_plan) {
                    local_folders.clone()
                } else {
                    let other_destination_group = find_existing(
                        self.ports.destination_groups(),
                        other_plan.destination_group_id(),
                        EntityKind::DestinationGroup,
                    )
                    .await?;
                    self.local_folders_of(&other_destination_group, &[]).await?
                };
                check_destinations_outside_sources(&source_group, &other_local_folders)?;
            } else if shares_destination_group(other_plan) {
                let other_source_group = find_existing(
                    self.ports.source_groups(),
                    other_plan.source_group_id(),
                    EntityKind::SourceGroup,
                )
                .await?;
                check_destinations_outside_sources(&other_source_group, &local_folders)?;
            }
        }
        let mut plan = previous_plan;
        plan.rename(edited.name);
        plan.change_schedule(edited.schedule);
        plan.change_retention_policy(edited.retention_policy);
        plan.change_usb_trigger_mode(edited.usb_trigger_mode);

        // Everything is valid now. Only the storage can still fail, and then the old versions return.
        self.save_places(&new_places).await?;
        if let Err(error) = self.ports.source_groups().save(&source_group).await {
            self.remove_places(&new_places).await;
            return Err(error.into());
        }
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
            self.remove_places(&new_places).await;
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
            self.remove_places(&new_places).await;
            return Err(error.into());
        }
        Ok(())
    }

    /// The destinations the user chose, and the folder places to save for newly picked folders.
    async fn resolve_choices(
        &self,
        choices: Vec<DestinationChoice>,
    ) -> Result<(Vec<Destination>, Vec<BackupPlace>), ConfigurationError> {
        let stored = self.ports.backup_places().list().await?;
        let mut new_places: Vec<BackupPlace> = Vec::new();
        let mut destinations = Vec::new();
        for choice in choices {
            let destination = match choice {
                DestinationChoice::Place(destination) => destination,
                DestinationChoice::NewFolder(path) => {
                    let kind = PlaceKind::Folder { path: path.clone() };
                    let existing = stored
                        .iter()
                        .chain(&new_places)
                        .find(|place| place.kind() == &kind);
                    let place_id = match existing {
                        Some(place) => place.id(),
                        None => {
                            let taken: Vec<Name> = stored
                                .iter()
                                .chain(&new_places)
                                .map(|place| place.name().clone())
                                .collect();
                            let place = BackupPlace::new(
                                BackupPlaceId::from_uuid(self.ports.id_generator().new_uuid()),
                                folder_place_name(&path, &taken)?,
                                kind,
                            );
                            let place_id = place.id();
                            new_places.push(place);
                            place_id
                        }
                    };
                    Destination {
                        place_id,
                        subfolder: None,
                    }
                }
            };
            destinations.push(destination);
        }
        Ok((destinations, new_places))
    }

    async fn save_places(&self, places: &[BackupPlace]) -> Result<(), ConfigurationError> {
        for (index, place) in places.iter().enumerate() {
            if let Err(error) = self.ports.backup_places().save(place).await {
                self.remove_places(&places[..index]).await;
                return Err(error.into());
            }
        }
        Ok(())
    }

    /// Takes back places saved for a change that failed afterwards.
    async fn remove_places(&self, places: &[BackupPlace]) {
        for place in places {
            // A place that can't be removed now only shows up as an unused place.
            let _ = self.ports.backup_places().delete(place.id()).await;
        }
    }
}

/// The folder's own name, numbered when another place has it, e.g. `Backups 2`.
///
/// A folder without a usable name, like the root of a drive, is named after its whole path.
fn folder_place_name(path: &AbsolutePath, taken: &[Name]) -> Result<Name, ConfigurationError> {
    let whole_path = path.as_path().display().to_string();
    let folder_name = path
        .as_path()
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    let base = folder_name
        .into_iter()
        .chain(std::iter::once(whole_path))
        .find_map(|text| {
            Name::new(&text.chars().take(MAXIMUM_NAME_LENGTH).collect::<String>()).ok()
        })
        .expect("an absolute path is never blank");
    base.with_free_number("", taken)
        .map_err(|EveryNumberTaken(name)| ConfigurationError::NameTaken(name))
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
                .map(DestinationChoice::NewFolder)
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
        assert_eq!(
            fixture.ports.backup_places.list().await.unwrap(),
            Vec::new(),
            "the folder place is taken back too"
        );
    }

    async fn place_names(fixture: &Fixture) -> Vec<String> {
        let mut names: Vec<String> = fixture
            .ports
            .backup_places
            .list()
            .await
            .unwrap()
            .iter()
            .map(|place| place.name().as_str().to_string())
            .collect();
        names.sort();
        names
    }

    #[tokio::test]
    async fn should_save_a_newly_picked_folder_as_a_place_named_after_it() {
        let fixture = Fixture::new();

        let plan_id = fixture
            .configuration
            .create_plan_with_new_groups(new_plan("Photos", &["/home/anna/photos"], &["/mnt/nas"]))
            .await
            .unwrap();

        let (_, _, destination_group) = stored(&fixture, plan_id).await;
        assert_eq!(place_names(&fixture).await, vec!["nas".to_string()]);
        assert_eq!(
            fixture.stored_folders(&destination_group).await,
            absolute_paths(&["/mnt/nas"])
        );
    }

    #[tokio::test]
    async fn should_reuse_the_place_of_a_folder_that_is_saved_already() {
        let fixture = Fixture::new();
        fixture.store_folder_places(&["/mnt/nas"]).await;

        fixture
            .configuration
            .create_plan_with_new_groups(new_plan("Photos", &["/home/anna/photos"], &["/mnt/nas"]))
            .await
            .unwrap();

        assert_eq!(place_names(&fixture).await, vec!["/mnt/nas".to_string()]);
    }

    #[tokio::test]
    async fn should_number_the_name_of_a_new_folder_place_when_it_is_taken() {
        let fixture = Fixture::new();

        fixture
            .configuration
            .create_plan_with_new_groups(new_plan(
                "Photos",
                &["/home/anna/photos"],
                &["/mnt/one/backups", "/mnt/two/backups"],
            ))
            .await
            .unwrap();

        assert_eq!(
            place_names(&fixture).await,
            vec!["backups".to_string(), "backups 2".to_string()]
        );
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
            fixture.stored_folders(&destination_group).await,
            absolute_paths(&["/mnt/usb"])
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
