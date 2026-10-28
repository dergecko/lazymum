//! A plan with its folders and destinations, created or changed as one together with newly picked folder places.

use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_place::{BackupPlace, PlaceKind};
use domain::configuration::backup_plan::{
    BackupPlan, UsbTriggerMode, check_destinations_outside_sources,
};
use domain::configuration::destinations::{Destination, Destinations};
use domain::configuration::retention_policy::RetentionPolicy;
use domain::configuration::schedule::Schedule;
use domain::configuration::sources::{Source, Sources};
use domain::ids::{BackupPlaceId, BackupPlanId};
use domain::name::{EveryNumberTaken, MAXIMUM_NAME_LENGTH, Name};

use super::{Configuration, ConfigurationError, ensure_name_is_free};
use crate::ports::Ports;
use crate::ports::id_generator::IdGenerator;
use crate::ports::repository::Repository;
use crate::use_cases::{EntityKind, find_existing};

/// Everything the user chooses for a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanChoices {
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
}

/// Where the user wants a plan to back up to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DestinationChoice {
    /// A stored backup place, or a folder inside it.
    Place(Destination),
    /// A folder picked right now, saved as a backup place with the plan unless one has its path.
    NewFolder(AbsolutePath),
}

/// A plan another computer backs up to a place, set up on this computer with its own folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanAdoption {
    /// The id from the plan folder's marker, so this computer uses the same plan folder.
    pub plan_id: BackupPlanId,
    /// The plan's name on this computer.
    pub name: Name,
    /// The source names from the newest snapshot, each with the folder it is on this computer.
    pub sources: Vec<Source>,
    /// Where to back up to, at least the place the plan was found on.
    pub destinations: Vec<DestinationChoice>,
    /// When it runs automatically. `None` for manual and USB runs only.
    pub schedule: Option<Schedule>,
    /// How many versions are kept.
    pub retention_policy: RetentionPolicy,
    /// What happens when one of its USB drives is plugged in.
    pub usb_trigger_mode: UsbTriggerMode,
}

impl<P: Ports> Configuration<P> {
    /// Creates the plan and the places of newly picked folders, or nothing at all when anything fails.
    pub async fn create_plan(
        &self,
        new_plan: PlanChoices,
    ) -> Result<BackupPlanId, ConfigurationError> {
        ensure_name_is_free(self.ports.plans(), &new_plan.name, None).await?;
        let sources = Sources::new(new_plan.source_folders)?;
        let (destinations, new_places) = self
            .checked_destinations(&sources, new_plan.destinations)
            .await?;
        let mut plan = BackupPlan::new(
            BackupPlanId::from_uuid(self.ports.id_generator().new_uuid()),
            new_plan.name,
            sources,
            destinations,
            new_plan.schedule,
            new_plan.retention_policy,
        );
        plan.change_usb_trigger_mode(new_plan.usb_trigger_mode);
        self.save_with_places(&plan, &new_places).await?;
        Ok(plan.id())
    }

    /// Sets up a plan found on a place under its own id, so its snapshots continue there, or nothing at all when anything fails.
    pub async fn adopt_plan(&self, adoption: PlanAdoption) -> Result<(), ConfigurationError> {
        if self.ports.plans().find(adoption.plan_id).await?.is_some() {
            return Err(ConfigurationError::PlanAlreadySetUp);
        }
        ensure_name_is_free(self.ports.plans(), &adoption.name, None).await?;
        let sources = Sources::with_names(adoption.sources)?;
        let (destinations, new_places) = self
            .checked_destinations(&sources, adoption.destinations)
            .await?;
        let mut plan = BackupPlan::new(
            adoption.plan_id,
            adoption.name,
            sources,
            destinations,
            adoption.schedule,
            adoption.retention_policy,
        );
        plan.change_usb_trigger_mode(adoption.usb_trigger_mode);
        self.save_with_places(&plan, &new_places).await
    }

    /// Changes the plan as one, together with the places of newly picked folders, or nothing at all when anything fails.
    ///
    /// A folder the plan keeps keeps its name in the snapshots.
    pub async fn edit_plan(
        &self,
        id: BackupPlanId,
        edited: PlanChoices,
    ) -> Result<(), ConfigurationError> {
        let mut plan = find_existing(self.ports.plans(), id, EntityKind::Plan).await?;
        ensure_name_is_free(self.ports.plans(), &edited.name, Some(id)).await?;
        let sources = plan.sources().with_folders(edited.source_folders)?;
        let (destinations, new_places) = self
            .checked_destinations(&sources, edited.destinations)
            .await?;
        plan.rename(edited.name);
        plan.change_sources(sources);
        plan.change_destinations(destinations);
        plan.change_schedule(edited.schedule);
        plan.change_retention_policy(edited.retention_policy);
        plan.change_usb_trigger_mode(edited.usb_trigger_mode);
        self.save_with_places(&plan, &new_places).await
    }

    /// The chosen destinations, checked to lie outside the sources, and the places to save for new folders.
    async fn checked_destinations(
        &self,
        sources: &Sources,
        choices: Vec<DestinationChoice>,
    ) -> Result<(Destinations, Vec<BackupPlace>), ConfigurationError> {
        let (destinations, new_places) = self.resolve_choices(choices).await?;
        let destinations = Destinations::new(destinations)?;
        check_destinations_outside_sources(
            sources,
            &self.local_folders_of(&destinations, &new_places).await?,
        )?;
        Ok((destinations, new_places))
    }

    /// Saves the new places and the plan. Only the storage can still fail, and then the new places go again.
    async fn save_with_places(
        &self,
        plan: &BackupPlan,
        new_places: &[BackupPlace],
    ) -> Result<(), ConfigurationError> {
        self.save_places(new_places).await?;
        if let Err(error) = self.ports.plans().save(plan).await {
            self.remove_places(new_places).await;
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

#[cfg(test)]
mod tests {
    use std::num::NonZeroU8;

    use domain::configuration::backup_plan::DestinationInsideSource;
    use domain::configuration::sources::{SourceName, SourcesError};
    use jiff::civil::time;

    use super::*;
    use crate::ports::repository::RepositoryError;
    use crate::use_cases::configuration::test_support::{Fixture, absolute_paths, name};

    fn new_plan(plan_name: &str, sources: &[&str], destinations: &[&str]) -> PlanChoices {
        PlanChoices {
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
        }
    }

    async fn stored_plans(fixture: &Fixture) -> usize {
        fixture.ports.plans.list().await.unwrap().len()
    }

    async fn stored(fixture: &Fixture, plan_id: BackupPlanId) -> BackupPlan {
        fixture.ports.plans.find(plan_id).await.unwrap().unwrap()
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

    async fn created_plan(fixture: &Fixture) -> BackupPlanId {
        fixture
            .configuration
            .create_plan(new_plan("Photos", &["/home/anna/photos"], &["/mnt/nas"]))
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn should_create_the_plan_with_its_folders_and_destinations() {
        let fixture = Fixture::new();
        let new_plan = PlanChoices {
            usb_trigger_mode: UsbTriggerMode::AskFirst,
            ..new_plan("Photos", &["/home/anna/photos"], &["/mnt/nas"])
        };

        let plan_id = fixture.configuration.create_plan(new_plan).await.unwrap();

        let plan = stored(&fixture, plan_id).await;
        assert_eq!(plan.name(), &name("Photos"));
        assert!(plan.schedule().is_some());
        assert_eq!(plan.usb_trigger_mode(), UsbTriggerMode::AskFirst);
        assert_eq!(
            plan.sources().folders(),
            absolute_paths(&["/home/anna/photos"])
        );
        assert_eq!(
            fixture.stored_folders(plan.destinations()).await,
            absolute_paths(&["/mnt/nas"])
        );
    }

    #[tokio::test]
    async fn should_create_nothing_when_the_plan_name_is_taken() {
        let fixture = Fixture::new();
        fixture
            .store_plan(300, "Photos", &["/home/anna"], &["/mnt/nas"])
            .await;

        let result = fixture
            .configuration
            .create_plan(new_plan("photos", &["/home/anna/photos"], &["/mnt/usb"]))
            .await;

        assert_eq!(result, Err(ConfigurationError::NameTaken(name("photos"))));
        assert_eq!(stored_plans(&fixture).await, 1);
        assert_eq!(place_names(&fixture).await, vec!["/mnt/nas".to_string()]);
    }

    #[tokio::test]
    async fn should_create_nothing_when_the_folders_are_invalid() {
        let fixture = Fixture::new();

        let result = fixture
            .configuration
            .create_plan(new_plan(
                "Photos",
                &["/home/anna", "/home/anna/photos"],
                &["/mnt/nas"],
            ))
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::InvalidSources(
                SourcesError::NestedSourceFolder {
                    outer: absolute_paths(&["/home/anna"]).remove(0),
                    inner: absolute_paths(&["/home/anna/photos"]).remove(0),
                }
            ))
        );
        assert_eq!(stored_plans(&fixture).await, 0);
        assert_eq!(place_names(&fixture).await, Vec::<String>::new());
    }

    #[tokio::test]
    async fn should_create_nothing_when_a_destination_lies_inside_a_source() {
        let fixture = Fixture::new();

        let result = fixture
            .configuration
            .create_plan(new_plan("Home", &["/home/anna"], &["/home/anna/backups"]))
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
        assert_eq!(stored_plans(&fixture).await, 0);
        assert_eq!(place_names(&fixture).await, Vec::<String>::new());
    }

    #[tokio::test]
    async fn should_take_back_the_new_places_when_the_plan_can_not_be_saved() {
        let fixture = Fixture::new();
        fixture
            .ports
            .plans
            .fail_next_save(RepositoryError::Unavailable(
                "database is locked".to_string(),
            ));

        let result = fixture
            .configuration
            .create_plan(new_plan("Photos", &["/home/anna/photos"], &["/mnt/nas"]))
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::Repository(
                RepositoryError::Unavailable("database is locked".to_string())
            ))
        );
        assert_eq!(stored_plans(&fixture).await, 0);
        assert_eq!(place_names(&fixture).await, Vec::<String>::new());
    }

    #[tokio::test]
    async fn should_save_a_newly_picked_folder_as_a_place_named_after_it() {
        let fixture = Fixture::new();

        created_plan(&fixture).await;

        assert_eq!(place_names(&fixture).await, vec!["nas".to_string()]);
    }

    #[tokio::test]
    async fn should_reuse_the_place_of_a_folder_that_is_saved_already() {
        let fixture = Fixture::new();
        fixture.store_folder_places(&["/mnt/nas"]).await;

        created_plan(&fixture).await;

        assert_eq!(place_names(&fixture).await, vec!["/mnt/nas".to_string()]);
    }

    #[tokio::test]
    async fn should_number_the_name_of_a_new_folder_place_when_it_is_taken() {
        let fixture = Fixture::new();

        fixture
            .configuration
            .create_plan(new_plan(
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

    #[tokio::test]
    async fn should_change_the_plan_with_its_folders_and_destinations() {
        let fixture = Fixture::new();
        let plan_id = created_plan(&fixture).await;
        let edited = PlanChoices {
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
            .edit_plan(plan_id, edited)
            .await
            .unwrap();

        let plan = stored(&fixture, plan_id).await;
        assert_eq!(plan.name(), &name("Family photos"));
        assert_eq!(plan.schedule(), None);
        assert_eq!(plan.retention_policy().versions_to_keep().get(), 7);
        assert_eq!(plan.usb_trigger_mode(), UsbTriggerMode::AskFirst);
        assert_eq!(
            plan.sources().folders(),
            absolute_paths(&["/home/anna/photos", "/home/anna/videos"])
        );
        assert_eq!(
            fixture.stored_folders(plan.destinations()).await,
            absolute_paths(&["/mnt/usb"])
        );
        assert_eq!(stored_plans(&fixture).await, 1);
    }

    #[tokio::test]
    async fn should_keep_the_snapshot_name_of_a_folder_the_plan_keeps() {
        let fixture = Fixture::new();
        let plan_id = created_plan(&fixture).await;

        fixture
            .configuration
            .edit_plan(
                plan_id,
                new_plan(
                    "Photos",
                    &["/mnt/old/photos", "/home/anna/photos"],
                    &["/mnt/nas"],
                ),
            )
            .await
            .unwrap();

        let plan = stored(&fixture, plan_id).await;
        let names: Vec<&str> = plan
            .sources()
            .list()
            .iter()
            .map(|source| source.name.as_str())
            .collect();
        assert_eq!(names, ["photos 2", "photos"]);
    }

    #[tokio::test]
    async fn should_change_nothing_when_a_destination_lies_inside_a_source() {
        let fixture = Fixture::new();
        let plan_id = created_plan(&fixture).await;
        let before = stored(&fixture, plan_id).await;

        let result = fixture
            .configuration
            .edit_plan(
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
            .create_plan(new_plan("Music", &["/home/anna/music"], &["/mnt/nas"]))
            .await
            .unwrap();
        let before = stored(&fixture, plan_id).await;

        let result = fixture
            .configuration
            .edit_plan(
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
            .edit_plan(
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
        assert_eq!(place_names(&fixture).await, vec!["nas".to_string()]);
    }

    fn adoption(plan_name: &str, sources: &[(&str, &str)], destination: &str) -> PlanAdoption {
        PlanAdoption {
            plan_id: BackupPlanId::from_uuid(uuid::Uuid::from_u128(77)),
            name: name(plan_name),
            sources: sources
                .iter()
                .map(|(source_name, folder)| Source {
                    name: SourceName::new(source_name).unwrap(),
                    folder: absolute_paths(&[folder]).remove(0),
                })
                .collect(),
            destinations: vec![DestinationChoice::NewFolder(
                absolute_paths(&[destination]).remove(0),
            )],
            schedule: None,
            retention_policy: RetentionPolicy::new(NonZeroU8::new(5).unwrap()),
            usb_trigger_mode: UsbTriggerMode::StartAtOnce,
        }
    }

    #[tokio::test]
    async fn should_set_up_a_plan_found_on_a_place_under_its_id_and_source_names() {
        let fixture = Fixture::new();

        fixture
            .configuration
            .adopt_plan(adoption(
                "Photos",
                &[("photos", "/home/anna/Pictures")],
                "/mnt/nas",
            ))
            .await
            .unwrap();

        let plan = stored(&fixture, BackupPlanId::from_uuid(uuid::Uuid::from_u128(77))).await;
        assert_eq!(plan.name(), &name("Photos"));
        assert_eq!(plan.sources().list()[0].name.as_str(), "photos");
        assert_eq!(
            plan.sources().folders(),
            absolute_paths(&["/home/anna/Pictures"])
        );
        assert_eq!(
            fixture.stored_folders(plan.destinations()).await,
            absolute_paths(&["/mnt/nas"])
        );
        assert_eq!(plan.retention_policy().versions_to_keep().get(), 5);
    }

    #[tokio::test]
    async fn should_refuse_a_plan_this_computer_has_already() {
        let fixture = Fixture::new();
        fixture
            .store_plan(77, "Daily", &["/home/anna"], &["/mnt/nas"])
            .await;

        let result = fixture
            .configuration
            .adopt_plan(adoption(
                "Photos",
                &[("photos", "/home/anna/photos")],
                "/mnt/nas",
            ))
            .await;

        assert_eq!(result, Err(ConfigurationError::PlanAlreadySetUp));
    }

    #[tokio::test]
    async fn should_refuse_to_set_up_a_plan_under_a_name_another_plan_has() {
        let fixture = Fixture::new();
        fixture
            .store_plan(300, "Photos", &["/home/anna"], &["/mnt/nas"])
            .await;

        let result = fixture
            .configuration
            .adopt_plan(adoption(
                "photos",
                &[("photos", "/home/bob/photos")],
                "/mnt/usb",
            ))
            .await;

        assert_eq!(result, Err(ConfigurationError::NameTaken(name("photos"))));
        assert_eq!(place_names(&fixture).await, vec!["/mnt/nas".to_string()]);
    }

    #[tokio::test]
    async fn should_refuse_to_set_up_a_plan_backing_up_into_its_own_folder() {
        let fixture = Fixture::new();

        let result = fixture
            .configuration
            .adopt_plan(adoption(
                "Home",
                &[("anna", "/home/anna")],
                "/home/anna/backups",
            ))
            .await;

        assert!(matches!(
            result,
            Err(ConfigurationError::DestinationInsideSource(_))
        ));
        assert_eq!(stored_plans(&fixture).await, 0);
    }

    #[tokio::test]
    async fn should_refuse_to_edit_a_plan_that_does_not_exist() {
        let fixture = Fixture::new();

        let result = fixture
            .configuration
            .edit_plan(
                BackupPlanId::from_uuid(uuid::Uuid::from_u128(999)),
                new_plan("Photos", &["/home/anna/photos"], &["/mnt/nas"]),
            )
            .await;

        assert_eq!(result, Err(ConfigurationError::NotFound(EntityKind::Plan)));
    }
}
