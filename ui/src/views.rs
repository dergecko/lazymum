//! The screens. They only read the view model and report what the user did.

pub(crate) mod history;
pub(crate) mod home;
pub(crate) mod wizard;

use api::ids::BackupPlanId;

/// Something the user did, applied to the view model by the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UserAction {
    /// Pressed the plan's main button.
    PressPlanButton(BackupPlanId),
    /// Chose to throw away the plan's unfinished backup.
    StartOver(BackupPlanId),
    /// Closed the message about the engine's refusal.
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
}

/// Which wizard list a picked folder goes into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FolderKind {
    /// A folder to back up.
    SourceFolder,
    /// A folder the backups go to.
    Destination,
}
