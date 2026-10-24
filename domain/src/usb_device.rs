//! A USB drive registered as a backup destination.

use crate::ids::DeviceId;
use crate::name::Name;

/// What happens when a registered drive is plugged in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsbTriggerMode {
    /// Start the plans that back up to this drive immediately.
    AutoStart,
    /// Mark the plans as ready and wait for the user to click "Backup Now".
    AwaitConfirmation,
}

/// A registered USB drive, recognized by the device id in its marker file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbDevice {
    id: DeviceId,
    label: Name,
    trigger_mode: UsbTriggerMode,
}

impl UsbDevice {
    /// Registers a drive.
    pub fn new(id: DeviceId, label: Name, trigger_mode: UsbTriggerMode) -> Self {
        Self {
            id,
            label,
            trigger_mode,
        }
    }

    /// The id stored in the drive's marker file.
    pub fn id(&self) -> DeviceId {
        self.id
    }

    /// The name shown to the user, e.g. "Blue USB stick".
    pub fn label(&self) -> &Name {
        &self.label
    }

    /// What happens when the drive is plugged in.
    pub fn trigger_mode(&self) -> UsbTriggerMode {
        self.trigger_mode
    }

    /// Changes the label.
    pub fn relabel(&mut self, label: Name) {
        self.label = label;
    }

    /// Changes what happens when the drive is plugged in.
    pub fn change_trigger_mode(&mut self, trigger_mode: UsbTriggerMode) {
        self.trigger_mode = trigger_mode;
    }

    /// Whether plugging the drive in starts its backups without asking.
    pub fn starts_backup_when_connected(&self) -> bool {
        self.trigger_mode == UsbTriggerMode::AutoStart
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_case::test_case;
    use uuid::Uuid;

    fn device(trigger_mode: UsbTriggerMode) -> UsbDevice {
        UsbDevice::new(
            DeviceId::from_uuid(Uuid::nil()),
            Name::new("Blue USB stick").unwrap(),
            trigger_mode,
        )
    }

    #[test_case(UsbTriggerMode::AutoStart, true ; "auto start")]
    #[test_case(UsbTriggerMode::AwaitConfirmation, false ; "await confirmation")]
    fn should_start_backup_when_connected_only_in_auto_start_mode(
        trigger_mode: UsbTriggerMode,
        expected: bool,
    ) {
        assert_eq!(
            device(trigger_mode).starts_backup_when_connected(),
            expected
        );
    }

    #[test]
    fn should_follow_changed_trigger_mode() {
        let mut device = device(UsbTriggerMode::AwaitConfirmation);

        device.change_trigger_mode(UsbTriggerMode::AutoStart);

        assert!(device.starts_backup_when_connected());
    }
}
