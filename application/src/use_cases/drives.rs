//! The drives plugged in right now, and registering one as a backup destination.

use std::sync::Arc;

use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_place::{BackupPlace, PlaceKind};
use domain::configuration::backup_plan::{BackupPlan, UsbTriggerMode};
use domain::ids::{BackupPlaceId, BackupPlanId};
use domain::name::Name;
use domain::run::execution_record::FileProblem;
use domain::snapshot::change_plan::DestinationCapabilities;
use domain::usb::marker_file::{Marker, marker_file_on};

use crate::ports::Ports;
use crate::ports::file_system::{FileSystem, FileSystemErrorKind};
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
    pub registered: Option<BackupPlace>,
    /// What it can store, `None` when it can't be written to.
    pub capabilities: Option<DestinationCapabilities>,
}

/// What a newly mounted volume turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recognition {
    /// A registered drive.
    Registered(BackupPlaceId),
    /// No registered drive, e.g. a stick without a marker or one registered elsewhere.
    NotRegistered,
    /// The marker couldn't be read yet, e.g. because the drive is still mounting. Worth a retry.
    NotReadableYet,
}

/// A plan backing up to a drive, and what it does when the drive is plugged in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanOnDrive {
    /// The plan.
    pub plan_id: BackupPlanId,
    /// Start at once or ask first.
    pub usb_trigger_mode: UsbTriggerMode,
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
        let registered = self.ports.backup_places().list().await?;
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
                        .find(|device| device.id() == marker.place_id)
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
    ) -> Result<BackupPlaceId, DriveError> {
        let volume = self.mounted_volume(mount_path).await?;
        let existing = self.marker_on(&volume.mount_path).await;
        let device_id = match existing {
            Some(marker) => marker.place_id,
            None => BackupPlaceId::from_uuid(self.ports.id_generator().new_uuid()),
        };
        let is_taken = self
            .ports
            .backup_places()
            .list()
            .await?
            .iter()
            .any(|device| device.id() != device_id && device.name().is_same_as(&label));
        if is_taken {
            return Err(DriveError::NameTaken(label));
        }
        if existing.is_none() {
            self.ports
                .file_system()
                .write_text_file(
                    &marker_file_on(&volume.mount_path),
                    &Marker {
                        place_id: device_id,
                    }
                    .to_file_contents(),
                )
                .await
                .map_err(|error| DriveError::CannotWriteMarker {
                    mount_path: volume.mount_path.clone(),
                    problem: error.kind.into(),
                })?;
        }
        self.ports
            .backup_places()
            .save(&BackupPlace::new(device_id, label, PlaceKind::UsbDrive))
            .await?;
        Ok(device_id)
    }

    /// Which registered drive, if any, is mounted at `mount_path`.
    pub async fn recognize(
        &self,
        mount_path: &AbsolutePath,
    ) -> Result<Recognition, RepositoryError> {
        let contents = self
            .ports
            .file_system()
            .read_text_file(&marker_file_on(mount_path))
            .await;
        let marker = match contents {
            Ok(contents) => Marker::parse(&contents).ok(),
            // Without a marker it's simply not a backup drive.
            Err(error) if error.kind == FileSystemErrorKind::NotFound => None,
            Err(_) => return Ok(Recognition::NotReadableYet),
        };
        let Some(marker) = marker else {
            return Ok(Recognition::NotRegistered);
        };
        let is_registered = self
            .ports
            .backup_places()
            .find(marker.place_id)
            .await?
            .is_some_and(|place| place.is_usb_drive());
        Ok(if is_registered {
            Recognition::Registered(marker.place_id)
        } else {
            Recognition::NotRegistered
        })
    }

    /// The enabled plans with a destination on the drive, the ones a plugged-in drive concerns.
    pub async fn plans_backing_up_to(
        &self,
        device_id: BackupPlaceId,
    ) -> Result<Vec<PlanOnDrive>, RepositoryError> {
        let destination_groups = self.ports.destination_groups().list().await?;
        let is_on_drive = |plan: &BackupPlan| {
            destination_groups
                .iter()
                .find(|group| group.id() == plan.destination_group_id())
                .is_some_and(|group| {
                    group
                        .destinations()
                        .iter()
                        .any(|destination| destination.is_at(device_id))
                })
        };
        Ok(self
            .ports
            .plans()
            .list()
            .await?
            .iter()
            .filter(|plan| plan.is_enabled() && is_on_drive(plan))
            .map(|plan| PlanOnDrive {
                plan_id: plan.id(),
                usb_trigger_mode: plan.usb_trigger_mode(),
            })
            .collect())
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
    use crate::testing::stored_plan::StoredPlan;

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
            place_id: BackupPlaceId::from_uuid(Uuid::from_u128(device_id)),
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

    fn device(id: u128, label: &str) -> BackupPlace {
        BackupPlace::new(
            BackupPlaceId::from_uuid(Uuid::from_u128(id)),
            name(label),
            PlaceKind::UsbDrive,
        )
    }

    #[tokio::test]
    async fn should_list_removable_and_marked_drives_with_their_registration() {
        let (ports, drives) = fixture();
        mount(&ports, "/", "", false);
        mount(&ports, "/media/stick", "STICK", true);
        mount(&ports, "/media/disk", "BACKUP", false);
        mark(&ports, "/media/disk", 7);
        ports
            .backup_places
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
            Ok(Marker {
                place_id: device_id
            })
        );
        assert_eq!(
            ports.backup_places.find(device_id).await.unwrap(),
            Some(BackupPlace::new(
                device_id,
                name("Blue stick"),
                PlaceKind::UsbDrive
            ))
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

        assert_eq!(device_id, BackupPlaceId::from_uuid(Uuid::from_u128(7)));
    }

    #[tokio::test]
    async fn should_rename_a_registered_drive_when_registering_it_again() {
        let (ports, drives) = fixture();
        mount(&ports, "/media/stick", "STICK", true);
        mark(&ports, "/media/stick", 7);
        ports
            .backup_places
            .save(&device(7, "Blue stick"))
            .await
            .unwrap();

        drives
            .register_drive(&absolute_path("/media/stick"), name("blue STICK"))
            .await
            .unwrap();

        assert_eq!(
            ports.backup_places.list().await.unwrap(),
            vec![device(7, "blue STICK")]
        );
    }

    #[tokio::test]
    async fn should_refuse_a_name_another_drive_has() {
        let (ports, drives) = fixture();
        mount(&ports, "/media/stick", "STICK", true);
        ports
            .backup_places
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
    async fn should_recognize_a_registered_drive_by_its_marker() {
        let (ports, drives) = fixture();
        mount(&ports, "/media/stick", "STICK", true);
        mark(&ports, "/media/stick", 7);
        ports
            .backup_places
            .save(&device(7, "Blue stick"))
            .await
            .unwrap();

        let recognition = drives.recognize(&absolute_path("/media/stick")).await;

        assert_eq!(
            recognition,
            Ok(Recognition::Registered(BackupPlaceId::from_uuid(
                Uuid::from_u128(7)
            )))
        );
    }

    #[tokio::test]
    async fn should_not_recognize_a_drive_without_marker_or_registration() {
        let (ports, drives) = fixture();
        mount(&ports, "/media/stick", "STICK", true);
        mount(&ports, "/media/elsewhere", "OTHER", true);
        mark(&ports, "/media/elsewhere", 8);

        let without_marker = drives.recognize(&absolute_path("/media/stick")).await;
        let registered_elsewhere = drives.recognize(&absolute_path("/media/elsewhere")).await;

        assert_eq!(without_marker, Ok(Recognition::NotRegistered));
        assert_eq!(registered_elsewhere, Ok(Recognition::NotRegistered));
    }

    #[tokio::test]
    async fn should_ask_to_try_again_when_the_marker_can_not_be_read_yet() {
        let (ports, drives) = fixture();
        mount(&ports, "/media/stick", "STICK", true);
        mark(&ports, "/media/stick", 7);
        ports
            .file_system
            .make_unreadable(&absolute_path("/media/stick/.lazymum-id"));

        let recognition = drives.recognize(&absolute_path("/media/stick")).await;

        assert_eq!(recognition, Ok(Recognition::NotReadableYet));
    }

    #[tokio::test]
    async fn should_find_the_enabled_plans_backing_up_to_a_drive() {
        let (ports, drives) = fixture();
        let mut asks_first = StoredPlan::default()
            .numbered(1)
            .to(&["/mnt/nas"])
            .also_to_drive(7, None)
            .store(&ports)
            .await;
        asks_first.change_usb_trigger_mode(UsbTriggerMode::AskFirst);
        ports.plans.save(&asks_first).await.unwrap();

        let plans = drives
            .plans_backing_up_to(BackupPlaceId::from_uuid(Uuid::from_u128(7)))
            .await
            .unwrap();

        assert_eq!(
            plans,
            vec![PlanOnDrive {
                plan_id: asks_first.id(),
                usb_trigger_mode: UsbTriggerMode::AskFirst,
            }]
        );
    }

    #[tokio::test]
    async fn should_leave_out_disabled_plans_and_plans_on_other_destinations() {
        let (ports, drives) = fixture();
        let mut disabled = StoredPlan::default()
            .numbered(1)
            .to_drive(7, None)
            .store(&ports)
            .await;
        disabled.disable();
        ports.plans.save(&disabled).await.unwrap();

        let plans = drives
            .plans_backing_up_to(BackupPlaceId::from_uuid(Uuid::from_u128(8)))
            .await
            .unwrap();
        let disabled_plans = drives
            .plans_backing_up_to(BackupPlaceId::from_uuid(Uuid::from_u128(7)))
            .await
            .unwrap();

        assert_eq!(plans, Vec::new());
        assert_eq!(disabled_plans, Vec::new());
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
        assert_eq!(ports.backup_places.list().await.unwrap(), Vec::new());
    }
}
