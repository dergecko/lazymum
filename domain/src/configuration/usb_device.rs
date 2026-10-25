//! A USB drive registered as a backup destination.

use crate::ids::DeviceId;
use crate::name::Name;

/// A registered USB drive, recognized by the device id in its marker file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbDevice {
    id: DeviceId,
    label: Name,
}

impl UsbDevice {
    /// Registers a drive.
    pub fn new(id: DeviceId, label: Name) -> Self {
        Self { id, label }
    }

    /// The id stored in the drive's marker file.
    pub fn id(&self) -> DeviceId {
        self.id
    }

    /// The name shown to the user, e.g. "Blue USB stick".
    pub fn label(&self) -> &Name {
        &self.label
    }

    /// Changes the label.
    pub fn relabel(&mut self, label: Name) {
        self.label = label;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn should_follow_a_changed_label() {
        let mut device = UsbDevice::new(
            DeviceId::from_uuid(Uuid::nil()),
            Name::new("Blue USB stick").unwrap(),
        );

        device.relabel(Name::new("Photos stick").unwrap());

        assert_eq!(device.label().as_str(), "Photos stick");
    }
}
