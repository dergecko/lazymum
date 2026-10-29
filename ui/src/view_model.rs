//! What the screens show, kept up to date from the engine's answers and events.

use std::collections::HashMap;
use std::path::PathBuf;

use api::ids::{BackupPlaceId, BackupPlanId};
use api::messages::{
    Command, CommandAccepted, CommandRejected, Event, Query, QueryResult, RejectionReason,
};
use api::views::{
    BackupPlaceView, HistoryEntryView, LanguageView, NewestSnapshotView, OutcomeView, PlanView,
    PreferencesView, ProgressView, TriggerView,
};

use crate::adoption::Adoption;
use crate::connection::{Incoming, Outgoing, RequestId};
use crate::history::{HISTORY_PAGE_SIZE, History};
use crate::localization::Localization;
use crate::places::{PlaceEditing, PlacesScreen};
use crate::plan_editor::PlanEditor;
use crate::wizard::{Wizard, WizardStep};

/// Whether a plan is running, as far as the user interface knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    /// Not running.
    Idle,
    /// The user pressed "Backup Now" and the engine hasn't confirmed yet.
    Starting,
    /// Running, whatever started it.
    Running,
    /// The user pressed "Stop" and the run hasn't ended yet.
    Stopping,
}

/// What the plan's main button offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanButton {
    /// Start a new backup.
    BackupNow,
    /// Continue an unfinished backup.
    Resume,
    /// Waiting for the run to start, disabled.
    Starting,
    /// Stop the running backup, keeping what it wrote.
    Stop,
    /// Waiting for the run to stop, disabled.
    Stopping,
}

impl PlanButton {
    /// Whether pressing the button does something.
    pub fn is_enabled(self) -> bool {
        matches!(self, Self::BackupNow | Self::Resume | Self::Stop)
    }
}

/// One plan as the plan list shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanCard {
    /// The plan's settings.
    pub plan: PlanView,
    /// Whether it runs.
    pub run_state: RunState,
    /// Progress of the destination being written, while running.
    pub progress: Option<ProgressView>,
    /// The newest history entry on each destination, in the plan's order, for "last backup" and "Resume".
    pub latest_entries: Vec<HistoryEntryView>,
    /// A drive the plan asks first about, plugged in and waiting for "Backup Now".
    pub ready_drive: Option<ReadyDrive>,
    /// The backup folders to choose from, while the list is open.
    pub newest_snapshots: Option<Vec<NewestSnapshotView>>,
    /// The user pressed "Backup Now" while another computer's newer backup waits, and is asked to sync first.
    pub is_asking_to_sync_first: bool,
    /// Files the last sync replaced that had changed on both computers, until the user dismisses them.
    pub replaced_by_sync: Vec<String>,
}

/// Whether the destination holds the current files after a run with this outcome.
pub fn is_backed_up(outcome: &OutcomeView) -> bool {
    matches!(outcome, OutcomeView::Success | OutcomeView::NothingChanged)
}

/// How a plan is doing, shown as the colour of its tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanStatus {
    /// Never backed up.
    NotBackedUpYet,
    /// Starting, running or stopping.
    Running,
    /// The latest run backed up everything.
    BackedUp,
    /// The latest run was partly successful, stopped, interrupted or skipped.
    NeedsAttention,
    /// The latest run failed.
    Failed,
}

impl PlanStatus {
    /// How much the user should look at it, the higher the more.
    fn urgency(self) -> u8 {
        match self {
            Self::BackedUp => 0,
            Self::Running => 1,
            Self::NotBackedUpYet => 2,
            Self::NeedsAttention => 3,
            Self::Failed => 4,
        }
    }
}

/// A part of the window chosen in the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    /// The plans, with the wizard and the history.
    Plans,
    /// The backup places, folders and drives.
    BackupPlaces,
    /// The settings of lazymum itself.
    Settings,
}

impl PlanCard {
    /// How the plan is doing, from the newest entry on each destination.
    ///
    /// It failed only when it failed everywhere. Backed up to some places but not others needs attention.
    pub fn status(&self) -> PlanStatus {
        if self.run_state != RunState::Idle {
            return PlanStatus::Running;
        }
        let outcomes: Vec<Option<&OutcomeView>> = self
            .latest_entries
            .iter()
            .map(|entry| entry.outcome.as_ref())
            .collect();
        if outcomes.is_empty() {
            PlanStatus::NotBackedUpYet
        } else if outcomes.contains(&None) {
            PlanStatus::Running
        } else if outcomes
            .iter()
            .all(|outcome| outcome.is_some_and(is_backed_up))
        {
            PlanStatus::BackedUp
        } else if outcomes
            .iter()
            .all(|outcome| matches!(outcome, Some(OutcomeView::Failed { .. })))
        {
            PlanStatus::Failed
        } else {
            PlanStatus::NeedsAttention
        }
    }

    /// What the main button offers right now.
    pub fn button(&self) -> PlanButton {
        match self.run_state {
            RunState::Starting => PlanButton::Starting,
            RunState::Running => PlanButton::Stop,
            RunState::Stopping => PlanButton::Stopping,
            RunState::Idle if self.has_unfinished_backup() => PlanButton::Resume,
            RunState::Idle => PlanButton::BackupNow,
        }
    }

    /// Whether an unfinished backup waits to be continued.
    pub fn has_unfinished_backup(&self) -> bool {
        self.latest_entries
            .iter()
            .any(|entry| entry.leaves_resumable_snapshot)
    }

    fn new(plan: PlanView) -> Self {
        Self {
            plan,
            run_state: RunState::Idle,
            progress: None,
            latest_entries: Vec::new(),
            ready_drive: None,
            newest_snapshots: None,
            is_asking_to_sync_first: false,
            replaced_by_sync: Vec::new(),
        }
    }
}

/// A plugged-in drive a plan waits to back up to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyDrive {
    /// The drive.
    pub device_id: BackupPlaceId,
    /// Its name, e.g. "Blue stick".
    pub label: String,
}

/// A request the view model waits for an answer to.
#[derive(Debug, Clone)]
enum Pending {
    ListPlans,
    LatestEntries(BackupPlanId),
    RunPlan(BackupPlanId),
    StopRun(BackupPlanId),
    DiscardUnfinishedBackup(BackupPlanId),
    CreatePlan,
    HistoryPage {
        plan_id: BackupPlanId,
        page_number: u32,
    },
    NewestSnapshots(BackupPlanId),
    ConnectedDrives,
    PlacesOverview,
    RegisterDrive,
    PlaceChange,
    BackupPlaces,
    EditPlan,
    DeletePlan,
    Preferences,
    AdoptionDrives,
    /// A drive picked to look on, made known to this computer first.
    AdoptionDrive {
        mount_path: PathBuf,
    },
    PlansOnPlace,
    AdoptPlan,
    /// Changed preferences, shown at once and put back to `previous` if the engine refuses.
    SetPreferences {
        previous: PreferencesView,
    },
}

/// The state behind every screen.
#[derive(Debug, Default)]
pub struct ViewModel {
    plans: Vec<PlanCard>,
    /// The backup places, for naming destinations and offering them in the forms.
    places: Vec<BackupPlaceView>,
    pending: HashMap<RequestId, Pending>,
    next_request_id: u64,
    /// The engine's latest refusal, shown until the user dismisses it.
    pub rejection: Option<RejectionReason>,
    /// The new-plan wizard, while it is open.
    pub wizard: Option<Wizard>,
    /// The page changing a plan, while it is open.
    pub editor: Option<PlanEditor>,
    /// The history screen, while it is open.
    pub history: Option<History>,
    /// The places screen, while it is open.
    pub places_screen: Option<PlacesScreen>,
    /// The screen setting up a plan from a backup, while it is open.
    pub adoption: Option<Adoption>,
    /// What the user chose for lazymum itself.
    pub preferences: PreferencesView,
    /// Whether the settings are shown.
    pub is_settings_open: bool,
    /// The texts in the chosen language.
    pub localization: Localization,
    /// The language from the command line or environment, which wins over the stored choice.
    forced_language: Option<LanguageView>,
    /// The computer's language, used while no language is chosen.
    system_language: LanguageView,
    /// A folder to show in the system file manager, taken by the app.
    folder_to_open: Option<PathBuf>,
    /// A folder the system file manager couldn't show, until the user dismisses it.
    pub unopened_folder: Option<PathBuf>,
}

impl ViewModel {
    /// An empty view model and the requests that fill it.
    ///
    /// The texts are in `forced_language` if given, otherwise in the stored choice or `system_language`.
    pub fn start(
        forced_language: Option<LanguageView>,
        system_language: LanguageView,
    ) -> (Self, Vec<Outgoing>) {
        let mut view_model = Self {
            localization: Localization::new(forced_language.unwrap_or(system_language)),
            forced_language,
            system_language,
            ..Self::default()
        };
        let outgoing = vec![
            view_model.ask(Query::ListPlans, Pending::ListPlans),
            view_model.ask(Query::ListBackupPlaces, Pending::BackupPlaces),
            view_model.ask(Query::GetPreferences, Pending::Preferences),
        ];
        (view_model, outgoing)
    }

    /// The plans in the engine's order.
    pub fn plans(&self) -> &[PlanCard] {
        &self.plans
    }

    /// The backup places sorted by name.
    pub fn places(&self) -> &[BackupPlaceView] {
        &self.places
    }

    /// How the plan needing the most attention is doing, `None` without plans.
    pub fn overall_status(&self) -> Option<PlanStatus> {
        self.plans
            .iter()
            .map(PlanCard::status)
            .max_by_key(|status| status.urgency())
    }

    /// The section shown right now.
    pub fn section(&self) -> Section {
        if self.wizard.is_some()
            || self.editor.is_some()
            || self.history.is_some()
            || self.adoption.is_some()
        {
            Section::Plans
        } else if self.places_screen.is_some() {
            Section::BackupPlaces
        } else if self.is_settings_open {
            Section::Settings
        } else {
            Section::Plans
        }
    }

    /// Closes whatever is open and shows the section, returning the requests it needs.
    pub fn show_section(&mut self, section: Section) -> Vec<Outgoing> {
        self.close_wizard();
        self.close_editor();
        self.close_history();
        self.close_places_screen();
        self.close_adoption();
        self.is_settings_open = false;
        match section {
            Section::Plans => Vec::new(),
            Section::BackupPlaces => self.open_places_screen(),
            Section::Settings => {
                self.is_settings_open = true;
                Vec::new()
            }
        }
    }

    /// Takes in a message from the engine and returns the follow-up requests it calls for.
    pub fn receive(&mut self, incoming: Incoming) -> Vec<Outgoing> {
        match incoming {
            Incoming::QueryAnswered { request_id, result } => {
                let pending = self.pending.remove(&request_id);
                self.answer_query(pending, result)
            }
            Incoming::CommandAnswered { request_id, result } => {
                let pending = self.pending.remove(&request_id);
                self.answer_command(pending, result)
            }
            Incoming::Event(event) => self.apply(*event),
        }
    }

    /// Presses the plan's main button and returns the command it sends, if it is enabled.
    pub fn press_plan_button(&mut self, plan_id: BackupPlanId) -> Vec<Outgoing> {
        let Some(card) = self.card_mut(plan_id) else {
            return Vec::new();
        };
        match card.button() {
            PlanButton::BackupNow | PlanButton::Resume if card.plan.waiting_sync.is_some() => {
                card.is_asking_to_sync_first = true;
                Vec::new()
            }
            PlanButton::BackupNow | PlanButton::Resume => {
                card.run_state = RunState::Starting;
                let command = Command::RunPlanNow {
                    plan_id,
                    even_if_sync_waits: false,
                };
                vec![self.command(command, Pending::RunPlan(plan_id))]
            }
            PlanButton::Stop => {
                card.run_state = RunState::Stopping;
                vec![self.command(Command::StopRun { plan_id }, Pending::StopRun(plan_id))]
            }
            PlanButton::Starting | PlanButton::Stopping => Vec::new(),
        }
    }

    /// Brings the newest backup another computer made onto the plan's folders.
    pub fn sync_plan(&mut self, plan_id: BackupPlanId) -> Vec<Outgoing> {
        let Some(card) = self.card_mut(plan_id) else {
            return Vec::new();
        };
        if card.run_state != RunState::Idle {
            return Vec::new();
        }
        card.is_asking_to_sync_first = false;
        card.replaced_by_sync = Vec::new();
        card.run_state = RunState::Starting;
        vec![self.command(Command::SyncPlanNow { plan_id }, Pending::RunPlan(plan_id))]
    }

    /// Closes the message about the files the last sync replaced.
    pub fn dismiss_replaced_files(&mut self, plan_id: BackupPlanId) {
        if let Some(card) = self.card_mut(plan_id) {
            card.replaced_by_sync = Vec::new();
        }
    }

    /// Backs up although another computer's newer backup waits, as the user decided.
    pub fn back_up_anyway(&mut self, plan_id: BackupPlanId) -> Vec<Outgoing> {
        let Some(card) = self.card_mut(plan_id) else {
            return Vec::new();
        };
        if card.run_state != RunState::Idle {
            return Vec::new();
        }
        card.is_asking_to_sync_first = false;
        card.run_state = RunState::Starting;
        let command = Command::RunPlanNow {
            plan_id,
            even_if_sync_waits: true,
        };
        vec![self.command(command, Pending::RunPlan(plan_id))]
    }

    /// Neither syncs nor backs up after asking.
    pub fn cancel_sync_question(&mut self, plan_id: BackupPlanId) {
        if let Some(card) = self.card_mut(plan_id) {
            card.is_asking_to_sync_first = false;
        }
    }

    /// Opens the screen setting up a plan from a backup and asks which drives are plugged in.
    pub fn open_adoption(&mut self) -> Vec<Outgoing> {
        self.adoption = Some(Adoption::default());
        vec![self.ask(Query::ListConnectedDrives, Pending::AdoptionDrives)]
    }

    /// Closes the screen without setting anything up.
    pub fn close_adoption(&mut self) {
        self.adoption = None;
    }

    /// Looks for plans below the picked folder.
    pub fn look_in_folder(&mut self, folder: PathBuf) -> Vec<Outgoing> {
        let Some(adoption) = self.adoption.as_mut() else {
            return Vec::new();
        };
        adoption.look_in_folder(folder);
        self.ask_plans_on_place()
    }

    /// Looks for plans on a plugged-in drive, making it known to this computer first if needed.
    ///
    /// A drive another computer marked keeps its id, so it becomes the same backup place here.
    pub fn look_on_drive(&mut self, mount_path: PathBuf) -> Vec<Outgoing> {
        let Some(adoption) = self.adoption.as_mut() else {
            return Vec::new();
        };
        let Some(drive) = adoption
            .drives
            .iter()
            .find(|drive| drive.mount_path == mount_path)
            .cloned()
        else {
            return Vec::new();
        };
        if let Some(place) = drive.registered {
            adoption.look_on_drive(place.id, mount_path);
            return self.ask_plans_on_place();
        }
        adoption.is_waiting = true;
        adoption.rejection = None;
        vec![self.command(
            Command::RegisterUsbDrive {
                mount_path: mount_path.clone(),
                label: drive.volume_label,
            },
            Pending::AdoptionDrive { mount_path },
        )]
    }

    /// Picks a found plan to set up on this computer.
    pub fn choose_plan_to_adopt(&mut self, plan_id: BackupPlanId) {
        let Some(adoption) = self.adoption.as_mut() else {
            return;
        };
        let found = adoption
            .found
            .iter()
            .flatten()
            .find(|plan| plan.plan_id == plan_id && !plan.is_set_up_here)
            .cloned();
        if let Some(found) = found {
            adoption.choose(found);
        }
    }

    /// Sets the chosen plan up, if every folder is chosen.
    pub fn adopt_plan(&mut self) -> Vec<Outgoing> {
        let Some(adoption) = self.adoption.as_mut() else {
            return Vec::new();
        };
        let Some(sent) = adoption.adoption() else {
            return Vec::new();
        };
        adoption.is_waiting = true;
        adoption.rejection = None;
        vec![self.command(Command::AdoptPlan { adoption: sent }, Pending::AdoptPlan)]
    }

    fn ask_plans_on_place(&mut self) -> Vec<Outgoing> {
        let Some(folder) = self
            .adoption
            .as_ref()
            .and_then(|adoption| adoption.place.as_ref())
            .map(|place| place.folder().clone())
        else {
            return Vec::new();
        };
        vec![self.ask(Query::ListPlansOnPlace { folder }, Pending::PlansOnPlace)]
    }

    /// Opens an empty new-plan wizard and asks for the backup places it can back up to.
    pub fn open_wizard(&mut self) -> Vec<Outgoing> {
        self.wizard = Some(Wizard::default());
        vec![self.ask(Query::ListBackupPlaces, Pending::BackupPlaces)]
    }

    /// Closes the wizard without creating anything.
    pub fn close_wizard(&mut self) {
        self.wizard = None;
    }

    /// Sends the plan the wizard collected, if it is complete.
    pub fn create_plan(&mut self) -> Vec<Outgoing> {
        let Some(wizard) = self.wizard.as_mut() else {
            return Vec::new();
        };
        if wizard.step != WizardStep::Summary || !wizard.can_go_next() {
            return Vec::new();
        }
        wizard.is_creating = true;
        wizard.rejection = None;
        let new_plan = wizard.new_plan(&self.localization);
        vec![self.command(Command::CreatePlan { plan: new_plan }, Pending::CreatePlan)]
    }

    /// Opens the page changing the plan and asks for what it shows, unless the plan runs.
    pub fn open_editor(&mut self, plan_id: BackupPlanId) -> Vec<Outgoing> {
        let Some(card) = self.plans.iter().find(|card| card.plan.id == plan_id) else {
            return Vec::new();
        };
        if card.run_state != RunState::Idle {
            return Vec::new();
        }
        let settings = card.plan.settings.clone();
        self.editor = Some(PlanEditor::new(plan_id, settings));
        vec![self.ask(Query::ListBackupPlaces, Pending::BackupPlaces)]
    }

    /// Closes the page changing a plan without saving.
    pub fn close_editor(&mut self) {
        self.editor = None;
    }

    /// Sends the changed plan, if the form is complete.
    pub fn save_edit(&mut self) -> Vec<Outgoing> {
        let Some(editor) = self.editor.as_mut() else {
            return Vec::new();
        };
        if !editor.can_save() {
            return Vec::new();
        }
        let Some(form) = editor.form.as_mut() else {
            return Vec::new();
        };
        editor.is_saving = true;
        form.rejection = None;
        let command = Command::EditPlanChoices {
            id: editor.plan_id,
            plan: form.new_plan(&self.localization),
        };
        vec![self.command(command, Pending::EditPlan)]
    }

    /// Deletes the plan open in the editor, unless the editor already waits for the engine.
    pub fn delete_plan(&mut self, plan_id: BackupPlanId) -> Vec<Outgoing> {
        let Some(editor) = self.editor.as_mut() else {
            return Vec::new();
        };
        if editor.plan_id != plan_id || editor.is_saving || editor.is_deleting {
            return Vec::new();
        }
        editor.is_deleting = true;
        if let Some(form) = editor.form.as_mut() {
            form.rejection = None;
        }
        vec![self.command(Command::DeletePlan { id: plan_id }, Pending::DeletePlan)]
    }

    /// The form open right now, the wizard's or the editor's, to add a picked folder to.
    pub fn open_form_mut(&mut self) -> Option<&mut Wizard> {
        match (&mut self.wizard, &mut self.editor) {
            (Some(wizard), _) => Some(wizard),
            (None, Some(editor)) => editor.form.as_mut(),
            (None, None) => None,
        }
    }

    /// Opens the plan's history and asks for its newest runs.
    pub fn open_history(&mut self, plan_id: BackupPlanId) -> Vec<Outgoing> {
        let Some(card) = self.card_mut(plan_id) else {
            return Vec::new();
        };
        let plan_name = card.plan.settings.name.clone();
        self.history = Some(History::new(plan_id, plan_name));
        self.load_older_runs()
    }

    /// Asks for the next page of the open history, unless there is none or one is on its way.
    pub fn load_older_runs(&mut self) -> Vec<Outgoing> {
        let Some(history) = self.history.as_mut() else {
            return Vec::new();
        };
        if !history.can_load_older_runs() {
            return Vec::new();
        }
        let plan_id = history.plan_id;
        let page_number = history.start_loading_next_page();
        vec![self.ask(
            Query::GetHistory {
                plan_id,
                page_number,
                page_size: HISTORY_PAGE_SIZE,
            },
            Pending::HistoryPage {
                plan_id,
                page_number,
            },
        )]
    }

    /// Closes the history screen.
    pub fn close_history(&mut self) {
        self.history = None;
    }

    /// Starts lazymum with the computer, or stops that.
    pub fn set_starts_with_computer(&mut self, starts_with_computer: bool) -> Vec<Outgoing> {
        let previous = self.preferences.clone();
        let preferences = PreferencesView {
            starts_with_computer,
            ..previous.clone()
        };
        self.preferences = preferences.clone();
        vec![self.command(
            Command::SetPreferences { preferences },
            Pending::SetPreferences { previous },
        )]
    }

    /// Chooses the language the window is shown in, `None` to follow the system.
    pub fn choose_language(&mut self, language: Option<LanguageView>) -> Vec<Outgoing> {
        let previous = self.preferences.clone();
        let preferences = PreferencesView {
            language,
            ..previous.clone()
        };
        // A click is the user's latest decision, so it also wins over the command line.
        self.forced_language = None;
        self.follow_preferences(preferences.clone());
        vec![self.command(
            Command::SetPreferences { preferences },
            Pending::SetPreferences { previous },
        )]
    }

    /// Opens the places screen and asks for the places and the drives plugged in right now.
    pub fn open_places_screen(&mut self) -> Vec<Outgoing> {
        self.places_screen = Some(PlacesScreen::default());
        self.reload_places_screen()
    }

    /// Opens the name field for a picked folder to save as a place, suggesting the folder's name.
    pub fn start_adding_folder_place(&mut self, path: PathBuf) {
        let Some(screen) = self.places_screen.as_mut() else {
            return;
        };
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        screen.editing = Some(PlaceEditing::AddFolder { path, name });
        screen.rejection = None;
    }

    /// Opens the name field for a place, starting from the name it has.
    pub fn start_renaming_place(&mut self, id: BackupPlaceId) {
        if let Some(screen) = self.places_screen.as_mut() {
            screen.start_renaming(id);
        }
    }

    /// Saves the place being named, if it has a name.
    pub fn save_place_edit(&mut self) -> Vec<Outgoing> {
        let Some(editing) = self
            .places_screen
            .as_ref()
            .and_then(|screen| screen.editing.clone())
        else {
            return Vec::new();
        };
        if editing.name().trim().is_empty() {
            return Vec::new();
        }
        let command = match editing {
            PlaceEditing::AddFolder { path, name } => Command::AddFolderPlace { name, path },
            PlaceEditing::Rename { id, name } => Command::RenamePlace { id, name },
        };
        self.change_place(command)
    }

    /// Points a folder place at another folder.
    pub fn move_folder_place(&mut self, id: BackupPlaceId, path: PathBuf) -> Vec<Outgoing> {
        self.change_place(Command::MoveFolderPlace { id, path })
    }

    /// Deletes a place no plan backs up to.
    pub fn delete_place(&mut self, id: BackupPlaceId) -> Vec<Outgoing> {
        self.change_place(Command::DeletePlace { id })
    }

    /// Sends a change of a place, one at a time.
    fn change_place(&mut self, command: Command) -> Vec<Outgoing> {
        let Some(screen) = self.places_screen.as_mut() else {
            return Vec::new();
        };
        if screen.is_saving {
            return Vec::new();
        }
        screen.is_saving = true;
        screen.rejection = None;
        vec![self.command(command, Pending::PlaceChange)]
    }

    /// Closes the places screen.
    pub fn close_places_screen(&mut self) {
        self.places_screen = None;
    }

    /// Registers the drive being named, if it has a name.
    pub fn register_drive(&mut self) -> Vec<Outgoing> {
        let Some(screen) = self.places_screen.as_mut() else {
            return Vec::new();
        };
        let Some(naming) = screen.naming.clone() else {
            return Vec::new();
        };
        if naming.label.trim().is_empty() || screen.is_registering {
            return Vec::new();
        }
        screen.is_registering = true;
        screen.rejection = None;
        vec![self.command(
            Command::RegisterUsbDrive {
                mount_path: naming.mount_path,
                label: naming.label,
            },
            Pending::RegisterDrive,
        )]
    }

    /// Asks where the plan's backups are, to open the only one or list them.
    pub fn open_backup_folder(&mut self, plan_id: BackupPlanId) -> Vec<Outgoing> {
        vec![self.ask(
            Query::ListNewestSnapshots { plan_id },
            Pending::NewestSnapshots(plan_id),
        )]
    }

    /// Closes the plan's list of backup folders.
    pub fn close_backup_folders(&mut self, plan_id: BackupPlanId) {
        if let Some(card) = self.card_mut(plan_id) {
            card.newest_snapshots = None;
        }
    }

    /// Shows a folder in the system file manager.
    pub fn open_folder(&mut self, folder: PathBuf) {
        self.folder_to_open = Some(folder);
    }

    /// The folder to show in the system file manager, once.
    pub fn take_folder_to_open(&mut self) -> Option<PathBuf> {
        self.folder_to_open.take()
    }

    /// Throws away the plan's unfinished backup, so the next run starts over.
    pub fn start_over(&mut self, plan_id: BackupPlanId) -> Vec<Outgoing> {
        vec![self.command(
            Command::DiscardUnfinishedBackup { plan_id },
            Pending::DiscardUnfinishedBackup(plan_id),
        )]
    }

    fn answer_query(&mut self, pending: Option<Pending>, result: QueryResult) -> Vec<Outgoing> {
        match (pending, result) {
            (Some(Pending::ListPlans), QueryResult::Plans(plans)) => self.show_plans(plans),
            (Some(Pending::LatestEntries(plan_id)), QueryResult::History(entries)) => {
                if let Some(card) = self.card_mut(plan_id) {
                    card.latest_entries = entries;
                }
                Vec::new()
            }
            (
                Some(Pending::HistoryPage {
                    plan_id,
                    page_number,
                }),
                QueryResult::History(entries),
            ) => {
                if let Some(history) = self.history_mut(plan_id) {
                    history.receive_page(page_number, entries);
                }
                Vec::new()
            }
            (Some(Pending::NewestSnapshots(plan_id)), QueryResult::NewestSnapshots(folders)) => {
                match folders.as_slice() {
                    [
                        NewestSnapshotView {
                            snapshot_folder: Some(folder),
                            ..
                        },
                    ] => self.folder_to_open = Some(folder.clone()),
                    _ => {
                        if let Some(card) = self.card_mut(plan_id) {
                            card.newest_snapshots = Some(folders);
                        }
                    }
                }
                Vec::new()
            }
            (Some(Pending::Preferences), QueryResult::Preferences(preferences)) => {
                self.follow_preferences(preferences);
                Vec::new()
            }
            (Some(Pending::BackupPlaces), QueryResult::BackupPlaces(places)) => {
                if let Some(wizard) = self.wizard.as_mut() {
                    wizard.available_places = places.clone();
                } else if let Some(editor) = self.editor.as_mut() {
                    editor.receive_places(places.clone(), &self.localization);
                }
                self.places = places;
                Vec::new()
            }
            (Some(Pending::PlacesOverview), QueryResult::BackupPlacesOverview(overview)) => {
                if let Some(screen) = self.places_screen.as_mut() {
                    screen.show_overview(overview);
                }
                Vec::new()
            }
            (Some(Pending::AdoptionDrives), QueryResult::ConnectedDrives(drives)) => {
                if let Some(adoption) = self.adoption.as_mut() {
                    adoption.drives = drives;
                }
                Vec::new()
            }
            (Some(Pending::PlansOnPlace), QueryResult::PlansOnPlace(plans)) => {
                if let Some(adoption) = self.adoption.as_mut() {
                    adoption.found = Some(plans);
                }
                Vec::new()
            }
            (Some(Pending::ConnectedDrives), QueryResult::ConnectedDrives(drives)) => {
                if let Some(screen) = self.places_screen.as_mut() {
                    screen.show(drives);
                }
                Vec::new()
            }
            (pending, QueryResult::Failed { reason }) => {
                if let Some(Pending::HistoryPage { plan_id, .. }) = pending
                    && let Some(history) = self.history_mut(plan_id)
                {
                    history.stop_loading();
                }
                self.rejection = Some(reason);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn answer_command(
        &mut self,
        pending: Option<Pending>,
        result: Result<CommandAccepted, CommandRejected>,
    ) -> Vec<Outgoing> {
        match (pending, result) {
            (
                Some(Pending::RunPlan(plan_id)),
                Err(CommandRejected {
                    reason: RejectionReason::SyncWaiting { waiting_sync },
                }),
            ) => {
                // The engine found a backup the card didn't know of yet, so it asks like the card would have.
                if let Some(card) = self.card_mut(plan_id) {
                    card.run_state = RunState::Idle;
                    card.plan.waiting_sync = Some(waiting_sync);
                    card.is_asking_to_sync_first = true;
                }
            }
            (Some(Pending::RunPlan(plan_id)), Err(rejected)) => {
                let is_running_anyway = rejected.reason == RejectionReason::AlreadyRunning;
                if let Some(card) = self.card_mut(plan_id) {
                    card.run_state = if is_running_anyway {
                        RunState::Running
                    } else {
                        RunState::Idle
                    };
                }
                if !is_running_anyway {
                    self.rejection = Some(rejected.reason);
                }
            }
            (Some(Pending::StopRun(plan_id)), Err(rejected)) => {
                // Not running anymore means the run ended on its own meanwhile.
                if let Some(card) = self.card_mut(plan_id) {
                    card.run_state = RunState::Idle;
                }
                if rejected.reason != RejectionReason::NotRunning {
                    self.rejection = Some(rejected.reason);
                }
            }
            (Some(Pending::CreatePlan), Ok(_)) => self.wizard = None,
            (Some(Pending::AdoptPlan), Ok(_)) => self.adoption = None,
            (
                Some(Pending::AdoptionDrive { mount_path }),
                Ok(CommandAccepted::UsbDriveRegistered(place_id)),
            ) => {
                if let Some(adoption) = self.adoption.as_mut() {
                    adoption.is_waiting = false;
                    adoption.look_on_drive(place_id, mount_path);
                }
                return self.ask_plans_on_place();
            }
            (Some(Pending::AdoptPlan | Pending::AdoptionDrive { .. }), Err(rejected)) => {
                match self.adoption.as_mut() {
                    Some(adoption) => {
                        adoption.is_waiting = false;
                        adoption.rejection = Some(rejected.reason);
                    }
                    None => self.rejection = Some(rejected.reason),
                }
            }
            (Some(Pending::EditPlan | Pending::DeletePlan), Ok(_)) => self.editor = None,
            (Some(Pending::EditPlan | Pending::DeletePlan), Err(rejected)) => {
                match self.editor.as_mut().and_then(|editor| {
                    editor.is_saving = false;
                    editor.is_deleting = false;
                    editor.is_confirming_deletion = false;
                    editor.form.as_mut()
                }) {
                    Some(form) => form.rejection = Some(rejected.reason),
                    None => self.rejection = Some(rejected.reason),
                }
            }
            (Some(Pending::SetPreferences { previous }), Err(rejected)) => {
                self.follow_preferences(previous);
                self.rejection = Some(rejected.reason);
            }
            (Some(Pending::PlaceChange), result) => {
                if let Some(screen) = self.places_screen.as_mut() {
                    screen.is_saving = false;
                    match result {
                        Ok(_) => screen.editing = None,
                        Err(rejected) => screen.rejection = Some(rejected.reason),
                    }
                }
            }
            (Some(Pending::RegisterDrive), result) => {
                if let Some(screen) = self.places_screen.as_mut() {
                    screen.is_registering = false;
                    match result {
                        Ok(_) => screen.naming = None,
                        Err(rejected) => screen.rejection = Some(rejected.reason),
                    }
                }
            }
            (Some(Pending::CreatePlan), Err(rejected)) => match self.wizard.as_mut() {
                Some(wizard) => wizard.show_rejection(rejected.reason),
                None => self.rejection = Some(rejected.reason),
            },
            // The engine marked the latest entry as started over, so it is read again.
            (Some(Pending::DiscardUnfinishedBackup(plan_id)), Ok(_)) => {
                return vec![self.ask_latest_entries(plan_id)];
            }
            (_, Err(rejected)) => self.rejection = Some(rejected.reason),
            _ => {}
        }
        Vec::new()
    }

    fn apply(&mut self, event: Event) -> Vec<Outgoing> {
        match event {
            Event::ConfigurationChanged => {
                let mut outgoing = vec![
                    self.ask(Query::ListPlans, Pending::ListPlans),
                    self.ask(Query::ListBackupPlaces, Pending::BackupPlaces),
                ];
                outgoing.extend(self.reload_places_screen_if_shown());
                return outgoing;
            }
            Event::RunStarted { plan_id, .. } => {
                if let Some(card) = self.card_mut(plan_id) {
                    card.ready_drive = None;
                    if card.run_state != RunState::Stopping {
                        card.run_state = RunState::Running;
                    }
                    card.progress = None;
                }
            }
            Event::BackupProgress {
                plan_id, progress, ..
            } => {
                if let Some(card) = self.card_mut(plan_id) {
                    if matches!(card.run_state, RunState::Idle | RunState::Starting) {
                        card.run_state = RunState::Running;
                    }
                    card.progress = Some(progress);
                }
            }
            Event::DestinationFinished { plan_id, entry } => {
                if let Some(history) = self.history_mut(plan_id) {
                    history.add_finished_run(entry.clone());
                }
                if let Some(card) = self.card_mut(plan_id) {
                    if entry.trigger == TriggerView::Sync && !entry.replaced_local_files.is_empty()
                    {
                        card.replaced_by_sync = entry.replaced_local_files.clone();
                    }
                    match card
                        .latest_entries
                        .iter_mut()
                        .find(|latest| latest.destination == entry.destination)
                    {
                        Some(latest) => *latest = entry,
                        None => card.latest_entries.push(entry),
                    }
                }
            }
            Event::RunFinished { plan_id } => {
                if let Some(card) = self.card_mut(plan_id) {
                    card.run_state = RunState::Idle;
                    card.progress = None;
                }
                // The run moves the plan's next scheduled time.
                return vec![self.ask(Query::ListPlans, Pending::ListPlans)];
            }
            // The answer to the refused command already carries the reason.
            Event::RunRejected { .. } => {}
            Event::PlanReady {
                plan_id,
                device_id,
                drive_label,
            } => {
                if let Some(card) = self.card_mut(plan_id) {
                    card.ready_drive = Some(ReadyDrive {
                        device_id,
                        label: drive_label,
                    });
                }
            }
            Event::DriveDisconnected { device_id } => {
                for card in &mut self.plans {
                    if card
                        .ready_drive
                        .as_ref()
                        .is_some_and(|ready| ready.device_id == device_id)
                    {
                        card.ready_drive = None;
                    }
                }
            }
            Event::DrivesChanged => return self.reload_places_screen_if_shown(),
            Event::PreferencesChanged { preferences } => self.follow_preferences(preferences),
            // The plan still runs, so only an open history shows the skipped run.
            Event::RunSkipped { plan_id, entry } => {
                if let Some(history) = self.history_mut(plan_id) {
                    history.add_finished_run(entry);
                }
            }
            // The Sync button only shows while a sync waits, so there is nothing to tell.
            Event::AlreadyInSync { .. } => {}
            Event::WaitingSyncChanged {
                plan_id,
                waiting_sync,
            } => {
                if let Some(card) = self.card_mut(plan_id) {
                    card.plan.waiting_sync = waiting_sync;
                }
            }
        }
        Vec::new()
    }

    /// Shows the plans, keeping what is known about plans that were shown before.
    fn show_plans(&mut self, plans: Vec<PlanView>) -> Vec<Outgoing> {
        let previous = std::mem::take(&mut self.plans);
        self.plans = plans
            .into_iter()
            .map(
                |plan| match previous.iter().find(|card| card.plan.id == plan.id) {
                    Some(known) => PlanCard {
                        plan,
                        ..known.clone()
                    },
                    None => PlanCard::new(plan),
                },
            )
            .collect();
        let plan_ids: Vec<BackupPlanId> = self.plans.iter().map(|card| card.plan.id).collect();
        plan_ids
            .into_iter()
            .map(|plan_id| self.ask_latest_entries(plan_id))
            .collect()
    }

    fn ask_latest_entries(&mut self, plan_id: BackupPlanId) -> Outgoing {
        self.ask(
            Query::GetLatestEntries { plan_id },
            Pending::LatestEntries(plan_id),
        )
    }

    fn card_mut(&mut self, plan_id: BackupPlanId) -> Option<&mut PlanCard> {
        self.plans.iter_mut().find(|card| card.plan.id == plan_id)
    }

    /// Takes over the preferences and shows the texts in their language.
    fn follow_preferences(&mut self, preferences: PreferencesView) {
        let language = self
            .forced_language
            .or(preferences.language)
            .unwrap_or(self.system_language);
        if language != self.localization.language() {
            self.localization = Localization::new(language);
        }
        self.preferences = preferences;
    }

    fn reload_places_screen_if_shown(&mut self) -> Vec<Outgoing> {
        if self.places_screen.is_none() {
            return Vec::new();
        }
        self.reload_places_screen()
    }

    /// Asks for the places and the drives again, as plans, drives and free space change.
    fn reload_places_screen(&mut self) -> Vec<Outgoing> {
        if let Some(screen) = self.places_screen.as_mut() {
            screen.start_loading_overview();
            screen.start_loading();
        }
        vec![
            self.ask(Query::GetBackupPlacesOverview, Pending::PlacesOverview),
            self.ask(Query::ListConnectedDrives, Pending::ConnectedDrives),
        ]
    }

    fn history_mut(&mut self, plan_id: BackupPlanId) -> Option<&mut History> {
        self.history
            .as_mut()
            .filter(|history| history.plan_id == plan_id)
    }

    fn ask(&mut self, query: Query, pending: Pending) -> Outgoing {
        let request_id = self.next_request_id(pending);
        Outgoing::Query { request_id, query }
    }

    fn command(&mut self, command: Command, pending: Pending) -> Outgoing {
        let request_id = self.next_request_id(pending);
        Outgoing::Command {
            request_id,
            command,
        }
    }

    fn next_request_id(&mut self, pending: Pending) -> RequestId {
        self.next_request_id += 1;
        let request_id = RequestId(self.next_request_id);
        self.pending.insert(request_id, pending);
        request_id
    }
}

#[cfg(test)]
mod tests;
