//! The drives screen: the drives plugged in right now, and registering one for backups.

use std::path::PathBuf;

use api::messages::RejectionReason;
use api::views::ConnectedDriveView;

/// A drive being named before it is registered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveNaming {
    /// Where the drive is mounted.
    pub mount_path: PathBuf,
    /// The name typed so far.
    pub label: String,
}

/// The drives screen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DrivesScreen {
    connected: Vec<ConnectedDriveView>,
    is_loading: bool,
    /// The drive being named, while the name field is open.
    pub naming: Option<DriveNaming>,
    /// Waiting for the engine to register the named drive.
    pub is_registering: bool,
    /// Why the engine refused to register the drive.
    pub rejection: Option<RejectionReason>,
}

impl DrivesScreen {
    /// The drives plugged in right now.
    pub fn connected(&self) -> &[ConnectedDriveView] {
        &self.connected
    }

    /// Whether the list is on its way.
    pub fn is_loading(&self) -> bool {
        self.is_loading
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
            .map_or_else(|| drive.volume_label.clone(), |device| device.label.clone());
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

    pub(crate) fn show(&mut self, connected: Vec<ConnectedDriveView>) {
        self.connected = connected;
        self.is_loading = false;
    }
}
