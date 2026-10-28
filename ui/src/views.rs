//! The screens. They only read the view model and report what the user did.

pub(crate) mod adoption;
pub(crate) mod history;
pub(crate) mod home;
pub(crate) mod language;
pub(crate) mod places;
pub(crate) mod plan_editor;
pub(crate) mod settings;
pub(crate) mod sidebar;
pub(crate) mod tiles;
pub(crate) mod wizard;

use std::path::PathBuf;

use api::ids::{BackupPlaceId, BackupPlanId};
use api::views::LanguageView;

use crate::view_model::Section;

/// Something the user did, applied to the view model by the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UserAction {
    /// Pressed the plan's main button.
    PressPlanButton(BackupPlanId),
    /// Chose to throw away the plan's unfinished backup.
    StartOver(BackupPlanId),
    /// Closed the message about what went wrong.
    DismissRejection,
    /// Opened the new-plan wizard.
    OpenWizard,
    /// Left the wizard without creating a plan.
    CloseWizard,
    /// Finished the wizard.
    CreatePlan,
    /// Asked for the folder dialog to add a folder to the wizard.
    PickFolder(FolderKind),
    /// Opened the page changing the plan.
    OpenEditor(BackupPlanId),
    /// Left the editor without saving.
    CloseEditor,
    /// Saved the changed plan.
    SaveEdit,
    /// Confirmed deleting the plan open in the editor.
    DeletePlan(BackupPlanId),
    /// Opened the plan's history.
    OpenHistory(BackupPlanId),
    /// Left the history.
    CloseHistory,
    /// Asked for the next page of the history.
    LoadOlderRuns,
    /// Asked to see the plan's backups in the file manager.
    OpenBackupFolder(BackupPlanId),
    /// Closed the plan's list of backup folders.
    CloseBackupFolders(BackupPlanId),
    /// Chose a backup folder from the list.
    OpenFolder(PathBuf),
    /// Chose a section in the sidebar.
    ShowSection(Section),
    /// Saved the folder being added as a place, or the new name of a place.
    SavePlaceEdit,
    /// Deleted a place no plan backs up to.
    DeletePlace(BackupPlaceId),
    /// Saved the name of the drive being named.
    RegisterDrive,
    /// Clicked the flag to switch to the other language.
    SwitchLanguage,
    /// Switched starting with the computer on or off.
    SetStartsWithComputer(bool),
    /// Chose a language, `None` to follow the computer.
    ChooseLanguage(Option<LanguageView>),
    /// Asked to sync the plan from another computer's newest backup.
    SyncPlan(BackupPlanId),
    /// Chose to back up although another computer's newer backup waits.
    BackUpAnyway(BackupPlanId),
    /// Chose neither to sync nor to back up.
    CancelSyncQuestion(BackupPlanId),
    /// Closed the message about the files a sync replaced.
    DismissReplacedFiles(BackupPlanId),
    /// Opened the screen setting up a plan from a backup.
    OpenAdoption,
    /// Left that screen without setting anything up.
    CloseAdoption,
    /// Chose a plugged-in drive to look for plans on.
    LookOnDrive(PathBuf),
    /// Chose a found plan to set up.
    ChoosePlanToAdopt(BackupPlanId),
    /// Set the chosen plan up.
    AdoptPlan,
}

/// Which wizard list a picked folder goes into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FolderKind {
    /// A folder to back up.
    SourceFolder,
    /// A folder the backups go to.
    Destination,
    /// A folder to save as a backup place.
    NewPlace,
    /// The new folder of a folder place.
    MovePlace(BackupPlaceId),
    /// A folder to look for plans in.
    AdoptionPlace,
    /// The folder here for a folder of the plan being set up, by its position.
    AdoptionSource(usize),
}
