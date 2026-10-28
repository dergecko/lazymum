//! The new-plan wizard's state: what the user entered, which step is shown and when they may go on.

use std::path::PathBuf;

use api::messages::RejectionReason;
use api::views::{
    BackupPlaceView, DestinationChoiceView, DestinationView, PlaceKindView, PlanSettingsView,
    PlanWithGroupsView, ScheduleView, TimeOfDayView, UsbTriggerModeView, WeekdayView,
};

use crate::localization::Localization;

/// Most versions the wizard lets the user keep.
pub const MAXIMUM_VERSIONS_TO_KEEP: u8 = 50;

/// The wizard's steps in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WizardStep {
    /// What should be backed up?
    SourceFolders,
    /// Where should the backup go?
    Destinations,
    /// When should it run?
    Schedule,
    /// How many versions should be kept?
    VersionsToKeep,
    /// Name and check.
    Summary,
}

/// The kinds of schedules the wizard offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleChoice {
    /// Only when the user clicks "Backup Now".
    Manual,
    /// Every day at a time.
    Daily,
    /// On chosen weekdays at a time.
    Weekly,
    /// Every few hours.
    EveryNumberOfHours,
}

/// A place chosen to back up to: a saved backup place or a folder picked right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceChoice {
    /// A saved backup place, folder or drive.
    Saved(BackupPlaceView),
    /// A folder picked right now, saved as a backup place with the plan.
    NewFolder(PathBuf),
}

/// A place chosen as a destination, with the folder inside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChosenPlace {
    /// The place.
    pub place: PlaceChoice,
    /// Folder inside the place as typed, empty for the place itself.
    pub subfolder: String,
}

impl ChosenPlace {
    /// Whether the place is a USB drive.
    pub fn is_usb_drive(&self) -> bool {
        matches!(
            &self.place,
            PlaceChoice::Saved(BackupPlaceView {
                kind: PlaceKindView::UsbDrive,
                ..
            })
        )
    }

    /// The folder inside the place, `/`-separated whatever the user typed, `None` for the place itself.
    pub fn subfolder(&self) -> Option<String> {
        let subfolder = self.subfolder.trim().replace('\\', "/");
        let subfolder = subfolder.trim_matches('/');
        (!subfolder.is_empty()).then(|| subfolder.to_string())
    }
}

/// Everything the user entered so far.
#[derive(Debug, Clone, PartialEq)]
pub struct Wizard {
    /// The step shown.
    pub step: WizardStep,
    /// Folders to back up, in the order they were added.
    pub source_folders: Vec<PathBuf>,
    /// Places to back up to, in the order they were added.
    pub chosen_places: Vec<ChosenPlace>,
    /// The saved backup places to choose from.
    pub available_places: Vec<BackupPlaceView>,
    /// What the plan does when one of its drives is plugged in.
    pub usb_trigger_mode: UsbTriggerModeView,
    /// Which kind of schedule is chosen.
    pub schedule_choice: ScheduleChoice,
    /// Time of day for daily and weekly schedules.
    pub time_of_day: TimeOfDayView,
    /// Days for weekly schedules.
    pub weekdays: Vec<WeekdayView>,
    /// Hours between runs for interval schedules.
    pub hours: u8,
    /// How many versions to keep.
    pub versions_to_keep: u8,
    /// The engine's refusal, shown on the step it concerns.
    pub rejection: Option<RejectionReason>,
    /// The plan is being created and the wizard waits for the engine.
    pub is_creating: bool,
    /// The name the user typed. `None` while the suggestion is used.
    typed_name: Option<String>,
}

impl Default for Wizard {
    fn default() -> Self {
        Self {
            step: WizardStep::SourceFolders,
            source_folders: Vec::new(),
            chosen_places: Vec::new(),
            available_places: Vec::new(),
            usb_trigger_mode: UsbTriggerModeView::StartAtOnce,
            schedule_choice: ScheduleChoice::Manual,
            time_of_day: TimeOfDayView { hour: 8, minute: 0 },
            weekdays: vec![
                WeekdayView::Monday,
                WeekdayView::Tuesday,
                WeekdayView::Wednesday,
                WeekdayView::Thursday,
                WeekdayView::Friday,
            ],
            hours: 6,
            versions_to_keep: 3,
            rejection: None,
            is_creating: false,
            typed_name: None,
        }
    }
}

impl WizardStep {
    fn following(self) -> Option<Self> {
        match self {
            Self::SourceFolders => Some(Self::Destinations),
            Self::Destinations => Some(Self::Schedule),
            Self::Schedule => Some(Self::VersionsToKeep),
            Self::VersionsToKeep => Some(Self::Summary),
            Self::Summary => None,
        }
    }

    fn preceding(self) -> Option<Self> {
        match self {
            Self::SourceFolders => None,
            Self::Destinations => Some(Self::SourceFolders),
            Self::Schedule => Some(Self::Destinations),
            Self::VersionsToKeep => Some(Self::Schedule),
            Self::Summary => Some(Self::VersionsToKeep),
        }
    }
}

impl Wizard {
    /// Adds a folder to back up, unless it is already listed.
    pub fn add_source_folder(&mut self, folder: PathBuf) {
        if !self.source_folders.contains(&folder) {
            self.source_folders.push(folder);
        }
    }

    /// Adds a picked folder to back up to, as its saved place if it has one, unless it is already listed.
    pub fn add_destination(&mut self, folder: PathBuf) {
        let saved = self
            .available_places
            .iter()
            .find(|place| matches!(&place.kind, PlaceKindView::Folder { path } if *path == folder));
        if let Some(place) = saved.cloned() {
            self.add_place(place);
        } else if !self
            .chosen_places
            .iter()
            .any(|chosen| chosen.place == PlaceChoice::NewFolder(folder.clone()))
        {
            self.chosen_places.push(ChosenPlace {
                place: PlaceChoice::NewFolder(folder),
                subfolder: String::new(),
            });
        }
    }

    /// Adds a saved backup place to back up to, unless it is already listed.
    pub fn add_place(&mut self, place: BackupPlaceView) {
        if !self.is_chosen(&place) {
            self.chosen_places.push(ChosenPlace {
                place: PlaceChoice::Saved(place),
                subfolder: String::new(),
            });
        }
    }

    /// The saved backup places not chosen yet.
    pub fn places_to_add(&self) -> Vec<BackupPlaceView> {
        self.available_places
            .iter()
            .filter(|place| !self.is_chosen(place))
            .cloned()
            .collect()
    }

    /// Whether one of the chosen places is a USB drive, so the plan needs to know what to do when it is plugged in.
    pub fn has_usb_drive(&self) -> bool {
        self.chosen_places.iter().any(ChosenPlace::is_usb_drive)
    }

    fn is_chosen(&self, place: &BackupPlaceView) -> bool {
        self.chosen_places.iter().any(|chosen| match &chosen.place {
            PlaceChoice::Saved(saved) => saved.id == place.id,
            PlaceChoice::NewFolder(_) => false,
        })
    }

    /// The form filled with a plan's settings, folders and destinations, to change them.
    ///
    /// Destinations are shown with their place from `places`, a place that is gone with a placeholder name.
    pub fn from_plan(
        settings: &PlanSettingsView,
        source_folders: &[PathBuf],
        destinations: &[DestinationView],
        places: Vec<BackupPlaceView>,
        localization: &Localization,
    ) -> Self {
        let mut wizard = Self {
            step: WizardStep::Summary,
            source_folders: source_folders.to_vec(),
            versions_to_keep: settings.versions_to_keep,
            usb_trigger_mode: settings.usb_trigger_mode,
            typed_name: Some(settings.name.clone()),
            ..Self::default()
        };
        for destination in destinations {
            let place = places
                .iter()
                .find(|place| place.id == destination.place_id)
                .cloned()
                .unwrap_or_else(|| BackupPlaceView {
                    id: destination.place_id,
                    name: localization.text("destination-unknown-place"),
                    kind: PlaceKindView::UsbDrive,
                });
            wizard.chosen_places.push(ChosenPlace {
                place: PlaceChoice::Saved(place),
                subfolder: destination.subfolder.clone().unwrap_or_default(),
            });
        }
        match &settings.schedule {
            None => wizard.schedule_choice = ScheduleChoice::Manual,
            Some(ScheduleView::Daily { time_of_day }) => {
                wizard.schedule_choice = ScheduleChoice::Daily;
                wizard.time_of_day = *time_of_day;
            }
            Some(ScheduleView::Weekly {
                weekdays,
                time_of_day,
            }) => {
                wizard.schedule_choice = ScheduleChoice::Weekly;
                wizard.weekdays = weekdays.clone();
                wizard.time_of_day = *time_of_day;
            }
            Some(ScheduleView::EveryNumberOfHours { hours }) => {
                wizard.schedule_choice = ScheduleChoice::EveryNumberOfHours;
                wizard.hours = *hours;
            }
        }
        wizard.available_places = places;
        wizard
    }

    /// Whether the current step is complete enough to go on.
    pub fn can_go_next(&self) -> bool {
        match self.step {
            WizardStep::Summary => self.is_step_complete(WizardStep::Summary) && !self.is_creating,
            step => self.is_step_complete(step),
        }
    }

    /// Whether every part is complete, as the one-page form needs it.
    pub fn is_complete(&self) -> bool {
        [
            WizardStep::SourceFolders,
            WizardStep::Destinations,
            WizardStep::Schedule,
            WizardStep::VersionsToKeep,
            WizardStep::Summary,
        ]
        .into_iter()
        .all(|step| self.is_step_complete(step))
    }

    fn is_step_complete(&self, step: WizardStep) -> bool {
        match step {
            WizardStep::SourceFolders => !self.source_folders.is_empty(),
            WizardStep::Destinations => !self.chosen_places.is_empty(),
            WizardStep::Schedule => match self.schedule_choice {
                ScheduleChoice::Weekly => !self.weekdays.is_empty(),
                ScheduleChoice::EveryNumberOfHours => self.hours > 0,
                ScheduleChoice::Manual | ScheduleChoice::Daily => true,
            },
            WizardStep::VersionsToKeep => {
                (1..=MAXIMUM_VERSIONS_TO_KEEP).contains(&self.versions_to_keep)
            }
            WizardStep::Summary => self.has_name(),
        }
    }

    /// Goes to the next step if the current one is complete.
    pub fn next(&mut self) {
        if self.can_go_next()
            && let Some(following) = self.step.following()
        {
            self.step = following;
            self.rejection = None;
        }
    }

    /// Goes to the previous step.
    pub fn back(&mut self) {
        if let Some(preceding) = self.step.preceding() {
            self.step = preceding;
        }
    }

    /// The plan's name: what the user typed, otherwise a suggestion from the folder names.
    pub fn name(&self, localization: &Localization) -> String {
        match &self.typed_name {
            Some(typed_name) => typed_name.clone(),
            None => self.suggested_name(localization),
        }
    }

    /// Replaces the suggested name with the user's own.
    pub fn set_name(&mut self, name: String) {
        self.typed_name = Some(name);
    }

    /// What the wizard collected, as the engine command expects it.
    pub fn new_plan(&self, localization: &Localization) -> PlanWithGroupsView {
        let schedule = match self.schedule_choice {
            ScheduleChoice::Manual => None,
            ScheduleChoice::Daily => Some(ScheduleView::Daily {
                time_of_day: self.time_of_day,
            }),
            ScheduleChoice::Weekly => Some(ScheduleView::Weekly {
                weekdays: self.weekdays.clone(),
                time_of_day: self.time_of_day,
            }),
            ScheduleChoice::EveryNumberOfHours => {
                Some(ScheduleView::EveryNumberOfHours { hours: self.hours })
            }
        };
        PlanWithGroupsView {
            name: self.name(localization).trim().to_string(),
            source_folders: self.source_folders.clone(),
            destinations: self
                .chosen_places
                .iter()
                .map(|chosen| match &chosen.place {
                    PlaceChoice::Saved(place) => DestinationChoiceView::Place(DestinationView {
                        place_id: place.id,
                        subfolder: chosen.subfolder(),
                    }),
                    PlaceChoice::NewFolder(path) => {
                        DestinationChoiceView::NewFolder { path: path.clone() }
                    }
                })
                .collect(),
            schedule,
            versions_to_keep: self.versions_to_keep,
            usb_trigger_mode: self.usb_trigger_mode,
            source_group_suffix: localization.text("group-suffix-source"),
            destination_group_suffix: localization.text("group-suffix-destination"),
        }
    }

    /// Shows why the engine refused the plan, on the step the reason concerns.
    pub fn show_rejection(&mut self, reason: RejectionReason) {
        self.is_creating = false;
        self.step = self.step_concerned_by(&reason).unwrap_or(self.step);
        self.rejection = Some(reason);
    }

    fn step_concerned_by(&self, reason: &RejectionReason) -> Option<WizardStep> {
        Some(match reason {
            RejectionReason::NoSourceFolders
            | RejectionReason::DuplicateSourceFolder { .. }
            | RejectionReason::DuplicateSourceName { .. }
            | RejectionReason::NestedSourceFolder { .. } => WizardStep::SourceFolders,
            RejectionReason::PathNotAbsolute { path }
            | RejectionReason::PathContainsParentComponent { path } => {
                if self.source_folders.contains(path) {
                    WizardStep::SourceFolders
                } else {
                    WizardStep::Destinations
                }
            }
            RejectionReason::NoDestinations
            | RejectionReason::DuplicateDestination { .. }
            | RejectionReason::DestinationInsideSource { .. }
            | RejectionReason::InvalidSubfolder { .. } => WizardStep::Destinations,
            RejectionReason::NoWeekdaysSelected
            | RejectionReason::InvalidTimeOfDay { .. }
            | RejectionReason::ZeroHourInterval => WizardStep::Schedule,
            RejectionReason::ZeroVersionsToKeep => WizardStep::VersionsToKeep,
            RejectionReason::EmptyName
            | RejectionReason::NameTooLong { .. }
            | RejectionReason::NameTaken { .. } => WizardStep::Summary,
            _ => return None,
        })
    }

    /// The folder names, e.g. `Documents, Pictures and Music`.
    /// Whether the plan has a name, typed or suggested from the folders.
    fn has_name(&self) -> bool {
        match &self.typed_name {
            Some(typed_name) => !typed_name.trim().is_empty(),
            None => !self.folder_names().is_empty(),
        }
    }

    fn suggested_name(&self, localization: &Localization) -> String {
        match self.folder_names().as_slice() {
            [] => String::new(),
            [only] => only.clone(),
            [all_but_last @ .., last] => localization.text_with(
                "plan-name-list",
                &[
                    ("others", all_but_last.join(", ").into()),
                    ("last", last.clone().into()),
                ],
            ),
        }
    }

    fn folder_names(&self) -> Vec<String> {
        self.source_folders
            .iter()
            .filter_map(|folder| folder.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect()
    }
}

#[cfg(test)]
mod tests;
