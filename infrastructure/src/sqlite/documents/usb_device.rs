//! The stored form of registered USB drives.

use domain::configuration::usb_device::UsbDevice;
use domain::ids::DeviceId;
use domain::name::Name;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::Document;

#[derive(Serialize, Deserialize)]
pub(in crate::sqlite) struct UsbDeviceDocument {
    id: Uuid,
    label: String,
}

impl Document for UsbDeviceDocument {
    type Aggregate = UsbDevice;

    fn from_aggregate(device: &UsbDevice) -> Self {
        Self {
            id: device.id().as_uuid(),
            label: device.label().as_str().to_string(),
        }
    }

    fn into_aggregate(self) -> Result<UsbDevice, String> {
        Ok(UsbDevice::new(
            DeviceId::from_uuid(self.id),
            Name::new(&self.label).map_err(|error| error.to_string())?,
        ))
    }
}
