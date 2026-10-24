//! The stored form of registered USB drives.

use domain::configuration::usb_device::{UsbDevice, UsbTriggerMode};
use domain::ids::DeviceId;
use domain::name::Name;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::Document;

#[derive(Serialize, Deserialize)]
enum UsbTriggerModeDocument {
    AutoStart,
    AwaitConfirmation,
}

#[derive(Serialize, Deserialize)]
pub(in crate::sqlite) struct UsbDeviceDocument {
    id: Uuid,
    label: String,
    trigger_mode: UsbTriggerModeDocument,
}

impl Document for UsbDeviceDocument {
    type Aggregate = UsbDevice;

    fn from_aggregate(device: &UsbDevice) -> Self {
        Self {
            id: device.id().as_uuid(),
            label: device.label().as_str().to_string(),
            trigger_mode: match device.trigger_mode() {
                UsbTriggerMode::AutoStart => UsbTriggerModeDocument::AutoStart,
                UsbTriggerMode::AwaitConfirmation => UsbTriggerModeDocument::AwaitConfirmation,
            },
        }
    }

    fn into_aggregate(self) -> Result<UsbDevice, String> {
        let trigger_mode = match self.trigger_mode {
            UsbTriggerModeDocument::AutoStart => UsbTriggerMode::AutoStart,
            UsbTriggerModeDocument::AwaitConfirmation => UsbTriggerMode::AwaitConfirmation,
        };
        Ok(UsbDevice::new(
            DeviceId::from_uuid(self.id),
            Name::new(&self.label).map_err(|error| error.to_string())?,
            trigger_mode,
        ))
    }
}
