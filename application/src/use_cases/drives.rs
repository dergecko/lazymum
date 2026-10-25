//! The drives plugged in right now, and registering one as a backup destination.

use std::sync::Arc;

use domain::absolute_path::AbsolutePath;
use domain::configuration::usb_device::UsbDevice;
use domain::ids::DeviceId;
use domain::name::Name;
use domain::run::execution_record::FileProblem;
use domain::snapshot::change_plan::DestinationCapabilities;
use domain::usb::marker_file::{Marker, marker_file_on};

use crate::ports::Ports;
use crate::ports::file_system::FileSystem;
use crate::ports::id_generator::IdGenerator;
use crate::ports::mounted_volumes::{MountedVolume, MountedVolumes};
use crate::ports::repository::{Repository, RepositoryError};

/// A drive plugged in right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectedDrive {
    /// Where its files are.
    pub mount_path: AbsolutePath,
    /// The name the operating system shows.
    pub volume_label: String,
    /// The registered drive it is, if it is one.
    pub registered: Option<UsbDevice>,
    /// What it can store, `None` when it can't be written to.
    pub capabilities: Option<DestinationCapabilities>,
}

/// Reasons a drive can't be registered.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DriveError {
    /// No drive is mounted there.
    #[error("no drive is mounted at `{0}`")]
    NotMounted(AbsolutePath),
    /// Another registered drive has the name.
    #[error("the name `{0}` is already used")]
    NameTaken(Name),
    /// The marker couldn't be written, e.g. because the drive is read only.
    #[error("the drive at `{mount_path}` can't be marked: {problem:?}")]
    CannotWriteMarker {
        /// Where the drive is mounted.
        mount_path: AbsolutePath,
        /// What went wrong.
        problem: FileProblem,
    },
    /// The storage failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// Lists and registers USB drives.
pub struct Drives<P: Ports> {
    ports: Arc<P>,
}

impl<P: Ports> Drives<P> {
    /// Creates the use case on top of the given ports.
    pub fn new(ports: Arc<P>) -> Self {
        Self { ports }
    }

    /// Drives that could be external and drives with a marker, sorted by where they are mounted.
    pub async fn connected_drives(&self) -> Result<Vec<ConnectedDrive>, RepositoryError> {
        let registered = self.ports.usb_devices().list().await?;
        let mut drives = Vec::new();
        for volume in self.ports.mounted_volumes().list().await {
            let marker = self.marker_on(&volume.mount_path).await;
            if !volume.could_be_external && marker.is_none() {
                continue;
            }
            let capabilities = self
                .ports
                .file_system()
                .destination_capabilities(&volume.mount_path)
                .await
                .ok();
            drives.push(ConnectedDrive {
                registered: marker.and_then(|marker| {
                    registered
                        .iter()
                        .find(|device| device.id() == marker.device_id)
                        .cloned()
                }),
                mount_path: volume.mount_path,
                volume_label: volume.label,
                capabilities,
            });
        }
        drives.sort_by(|first, second| first.mount_path.cmp(&second.mount_path));
        Ok(drives)
    }

    /// Marks the drive at `mount_path` as a backup destination named `label`.
    ///
    /// A drive marked before, e.g. by an earlier installation, keeps its id, so its backups stay its own.
    pub async fn register_drive(
        &self,
        mount_path: &AbsolutePath,
        label: Name,
    ) -> Result<DeviceId, DriveError> {
        let volume = self.mounted_volume(mount_path).await?;
        let existing = self.marker_on(&volume.mount_path).await;
        let device_id = match existing {
            Some(marker) => marker.device_id,
            None => DeviceId::from_uuid(self.ports.id_generator().new_uuid()),
        };
        let is_taken = self
            .ports
            .usb_devices()
            .list()
            .await?
            .iter()
            .any(|device| device.id() != device_id && device.label().is_same_as(&label));
        if is_taken {
            return Err(DriveError::NameTaken(label));
        }
        if existing.is_none() {
            self.ports
                .file_system()
                .write_text_file(
                    &marker_file_on(&volume.mount_path),
                    &Marker { device_id }.to_file_contents(),
                )
                .await
                .map_err(|error| DriveError::CannotWriteMarker {
                    mount_path: volume.mount_path.clone(),
                    problem: error.kind.into(),
                })?;
        }
        self.ports
            .usb_devices()
            .save(&UsbDevice::new(device_id, label))
            .await?;
        Ok(device_id)
    }

    async fn mounted_volume(&self, mount_path: &AbsolutePath) -> Result<MountedVolume, DriveError> {
        self.ports
            .mounted_volumes()
            .list()
            .await
            .into_iter()
            .find(|volume| &volume.mount_path == mount_path)
            .ok_or_else(|| DriveError::NotMounted(mount_path.clone()))
    }

    /// The marker at the root of the volume, if it has a readable one.
    async fn marker_on(&self, mount_path: &AbsolutePath) -> Option<Marker> {
        let contents = self
            .ports
            .file_system()
            .read_text_file(&marker_file_on(mount_path))
            .await
            .ok()?;
        Marker::parse(&contents).ok()
    }
}

#[cfg(test)]
mod tests {
    use domain::snapshot::change_plan::DestinationCapabilities;
    use uuid::Uuid;

    use super::*;
    use crate::testing::in_memory_file_system::InMemoryFileSystem;
    use crate::testing::in_memory_ports::InMemoryPorts;
    use crate::testing::paths::{absolute_path, at_second};

    fn fixture() -> (Arc<InMemoryPorts>, Drives<InMemoryPorts>) {
        let ports = Arc::new(InMemoryPorts::starting_at(
            "2026-05-12T10:00[Europe/Berlin]".parse().unwrap(),
        ));
        let drives = Drives::new(Arc::clone(&ports));
        (ports, drives)
    }

    fn mount(ports: &InMemoryPorts, mount_path: &str, label: &str, could_be_external: bool) {
        ports.file_system.add_directory(&absolute_path(mount_path));
        ports.mounted_volumes.mount(MountedVolume {
            mount_path: absolute_path(mount_path),
            label: label.to_string(),
            could_be_external,
        });
    }

    fn mark(ports: &InMemoryPorts, mount_path: &str, device_id: u128) {
        let marker = Marker {
            device_id: DeviceId::from_uuid(Uuid::from_u128(device_id)),
        };
        ports.file_system.add_file(
            &marker_file_on(&absolute_path(mount_path)),
            marker.to_file_contents().as_bytes(),
            at_second(0),
        );
    }

    fn name(text: &str) -> Name {
        Name::new(text).unwrap()
    }

    fn device(id: u128, label: &str) -> UsbDevice {
        UsbDevice::new(DeviceId::from_uuid(Uuid::from_u128(id)), name(label))
    }

    #[tokio::test]
    async fn should_list_removable_and_marked_drives_with_their_registration() {
        let (ports, drives) = fixture();
        mount(&ports, "/", "", false);
        mount(&ports, "/media/stick", "STICK", true);
        mount(&ports, "/media/disk", "BACKUP", false);
        mark(&ports, "/media/disk", 7);
        ports
            .usb_devices
            .save(&device(7, "Big disk"))
            .await
            .unwrap();
        let fat = DestinationCapabilities {
            supports_hard_links: false,
            supports_symbolic_links: false,
            maximum_file_size_in_bytes: Some(4_294_967_295),
        };
        ports
            .file_system
            .set_capabilities(&absolute_path("/media/stick"), fat);

        let connected = drives.connected_drives().await.unwrap();

        assert_eq!(
            connected,
            vec![
                ConnectedDrive {
                    mount_path: absolute_path("/media/disk"),
                    volume_label: "BACKUP".to_string(),
                    registered: Some(device(7, "Big disk")),
                    capabilities: Some(InMemoryFileSystem::FULL_FEATURED),
                },
                ConnectedDrive {
                    mount_path: absolute_path("/media/stick"),
                    volume_label: "STICK".to_string(),
                    registered: None,
                    capabilities: Some(fat),
                },
            ]
        );
    }

    #[tokio::test]
    async fn should_register_a_drive_by_marking_it_and_storing_it() {
        let (ports, drives) = fixture();
        mount(&ports, "/media/stick", "STICK", true);

        let device_id = drives
            .register_drive(&absolute_path("/media/stick"), name("Blue stick"))
            .await
            .unwrap();

        let marker = ports
            .file_system
            .file_contents(&absolute_path("/media/stick/.lazymum-id"))
            .unwrap();
        assert_eq!(
            Marker::parse(&String::from_utf8(marker).unwrap()),
            Ok(Marker { device_id })
        );
        assert_eq!(
            ports.usb_devices.find(device_id).await.unwrap(),
            Some(UsbDevice::new(device_id, name("Blue stick")))
        );
    }

    #[tokio::test]
    async fn should_keep_the_id_of_a_drive_marked_before() {
        let (ports, drives) = fixture();
        mount(&ports, "/media/stick", "STICK", true);
        mark(&ports, "/media/stick", 7);

        let device_id = drives
            .register_drive(&absolute_path("/media/stick"), name("Blue stick"))
            .await
            .unwrap();

        assert_eq!(device_id, DeviceId::from_uuid(Uuid::from_u128(7)));
    }

    #[tokio::test]
    async fn should_rename_a_registered_drive_when_registering_it_again() {
        let (ports, drives) = fixture();
        mount(&ports, "/media/stick", "STICK", true);
        mark(&ports, "/media/stick", 7);
        ports
            .usb_devices
            .save(&device(7, "Blue stick"))
            .await
            .unwrap();

        drives
            .register_drive(&absolute_path("/media/stick"), name("blue STICK"))
            .await
            .unwrap();

        assert_eq!(
            ports.usb_devices.list().await.unwrap(),
            vec![device(7, "blue STICK")]
        );
    }

    #[tokio::test]
    async fn should_refuse_a_name_another_drive_has() {
        let (ports, drives) = fixture();
        mount(&ports, "/media/stick", "STICK", true);
        ports
            .usb_devices
            .save(&device(7, "Blue stick"))
            .await
            .unwrap();

        let result = drives
            .register_drive(&absolute_path("/media/stick"), name("blue stick"))
            .await;

        assert_eq!(result, Err(DriveError::NameTaken(name("blue stick"))));
        assert_eq!(
            ports
                .file_system
                .file_contents(&absolute_path("/media/stick/.lazymum-id")),
            None
        );
    }

    #[tokio::test]
    async fn should_refuse_a_drive_that_is_not_mounted() {
        let (_, drives) = fixture();

        let result = drives
            .register_drive(&absolute_path("/media/stick"), name("Blue stick"))
            .await;

        assert_eq!(
            result,
            Err(DriveError::NotMounted(absolute_path("/media/stick")))
        );
    }

    #[tokio::test]
    async fn should_store_nothing_when_the_drive_can_not_be_marked() {
        let (ports, drives) = fixture();
        mount(&ports, "/media/stick", "STICK", true);
        ports.file_system.unplug(&absolute_path("/media/stick"));

        let result = drives
            .register_drive(&absolute_path("/media/stick"), name("Blue stick"))
            .await;

        assert_eq!(
            result,
            Err(DriveError::CannotWriteMarker {
                mount_path: absolute_path("/media/stick"),
                problem: FileProblem::NotFound,
            })
        );
        assert_eq!(ports.usb_devices.list().await.unwrap(), Vec::new());
    }
}
