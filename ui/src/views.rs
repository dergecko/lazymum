//! The screens. They only read the view model and report what the user did.

pub(crate) mod drives;
pub(crate) mod history;
pub(crate) mod home;
pub(crate) mod language;
pub(crate) mod settings;
pub(crate) mod wizard;

use std::path::PathBuf;

use api::ids::BackupPlanId;
use api::views::LanguageView;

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
    /// Opened the drives screen.
    OpenDrives,
    /// Left the drives screen.
    CloseDrives,
    /// Saved the name of the drive being named.
    RegisterDrive,
    /// Clicked the flag to switch to the other language.
    SwitchLanguage,
    /// Opened the settings.
    OpenSettings,
    /// Left the settings.
    CloseSettings,
    /// Switched starting with the computer on or off.
    SetStartsWithComputer(bool),
    /// Chose a language, `None` to follow the computer.
    ChooseLanguage(Option<LanguageView>),
}

/// Which wizard list a picked folder goes into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FolderKind {
    /// A folder to back up.
    SourceFolder,
    /// A folder the backups go to.
    Destination,
}
