//! The places screen: every backup place with its plans, changing places, and drives plugged in to use.

use std::path::PathBuf;

use api::ids::BackupPlaceId;
use api::messages::RejectionReason;
use api::views::{BackupPlaceOverviewView, ConnectedDriveView};

/// A change of a place typed on the places screen, before it is saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceEditing {
    /// A picked folder to save as a place, with the name typed so far.
    AddFolder {
        /// The folder.
        path: PathBuf,
        /// The name typed so far.
        name: String,
    },
    /// A new name for a place.
    Rename {
        /// The place.
        id: BackupPlaceId,
        /// The name typed so far.
        name: String,
    },
}

impl PlaceEditing {
    /// The name typed so far, to edit it.
    pub fn name_mut(&mut self) -> &mut String {
        match self {
            Self::AddFolder { name, .. } | Self::Rename { name, .. } => name,
        }
    }

    /// The name typed so far.
    pub fn name(&self) -> &str {
        match self {
            Self::AddFolder { name, .. } | Self::Rename { name, .. } => name,
        }
    }
}

/// A drive being named before it is registered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveNaming {
    /// Where the drive is mounted.
    pub mount_path: PathBuf,
    /// The name typed so far.
    pub label: String,
}

/// The places screen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlacesScreen {
    overview: Vec<BackupPlaceOverviewView>,
    is_loading_overview: bool,
    connected: Vec<ConnectedDriveView>,
    is_loading: bool,
    /// The change of a place being typed, while the name field is open.
    pub editing: Option<PlaceEditing>,
    /// Waiting for the engine to change a place.
    pub is_saving: bool,
    /// The drive being named, while the name field is open.
    pub naming: Option<DriveNaming>,
    /// Waiting for the engine to register the named drive.
    pub is_registering: bool,
    /// Why the engine refused to register a drive or change a place.
    pub rejection: Option<RejectionReason>,
}

impl PlacesScreen {
    /// The drives plugged in right now.
    pub fn connected(&self) -> &[ConnectedDriveView] {
        &self.connected
    }

    /// Every backup place sorted by name, with its plans and where it is.
    pub fn overview(&self) -> &[BackupPlaceOverviewView] {
        &self.overview
    }

    /// The drives plugged in that aren't used for backups yet.
    pub fn new_drives(&self) -> Vec<ConnectedDriveView> {
        self.connected
            .iter()
            .filter(|drive| drive.registered.is_none())
            .cloned()
            .collect()
    }

    /// Whether the places or the drives are on their way.
    pub fn is_loading(&self) -> bool {
        self.is_loading || self.is_loading_overview
    }

    /// Opens the name field for a place, starting from the name it has.
    pub fn start_renaming(&mut self, id: BackupPlaceId) {
        let Some(overview) = self
            .overview
            .iter()
            .find(|overview| overview.place.id == id)
        else {
            return;
        };
        let name = overview.place.name.clone();
        self.editing = Some(PlaceEditing::Rename { id, name });
        self.rejection = None;
    }

    /// Closes the name field of a place without saving.
    pub fn cancel_editing(&mut self) {
        self.editing = None;
        self.rejection = None;
    }

    /// Opens the name field for the drive at `mount_path`, suggesting the name it has.
    pub fn start_naming(&mut self, mount_path: PathBuf) {
        let Some(drive) = self
            .connected
            .iter()
            .find(|drive| drive.mount_path == mount_path)
        else {
            return;
        };
        let label = drive
            .registered
            .as_ref()
            .map_or_else(|| drive.volume_label.clone(), |place| place.name.clone());
        self.naming = Some(DriveNaming { mount_path, label });
        self.rejection = None;
    }

    /// Closes the name field without registering.
    pub fn cancel_naming(&mut self) {
        self.naming = None;
        self.rejection = None;
    }

    pub(crate) fn start_loading(&mut self) {
        self.is_loading = true;
    }

    pub(crate) fn start_loading_overview(&mut self) {
        self.is_loading_overview = true;
    }

    pub(crate) fn show_overview(&mut self, overview: Vec<BackupPlaceOverviewView>) {
        self.overview = overview;
        self.is_loading_overview = false;
    }

    pub(crate) fn show(&mut self, connected: Vec<ConnectedDriveView>) {
        self.connected = connected;
        self.is_loading = false;
    }
}
