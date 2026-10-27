//! Where backup places are right now, and an overview of every place for the user.

use std::sync::Arc;

use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_place::{BackupPlace, PlaceKind};
use domain::ids::BackupPlaceId;
use domain::name::Name;
use domain::snapshot::change_plan::DestinationCapabilities;
use domain::usb::marker_file::{Marker, marker_file_on};

use crate::ports::Ports;
use crate::ports::file_system::FileSystem;
use crate::ports::mounted_volumes::MountedVolumes;
use crate::ports::repository::{Repository, RepositoryError};

/// A backup place as the user sees it on the places screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceOverview {
    /// The place.
    pub place: BackupPlace,
    /// Names of the plans backing up into it, sorted.
    pub used_by: Vec<Name>,
    /// Where it is right now: the folder, or where the drive is mounted. `None` when it isn't available.
    pub root: Option<AbsolutePath>,
    /// Free space where it is, `None` when it isn't available or the system doesn't tell.
    pub free_space_in_bytes: Option<u64>,
    /// What it can store, `None` when it isn't available or can't be written to.
    pub capabilities: Option<DestinationCapabilities>,
}

/// Lists the backup places with what the user should know about each.
pub struct BackupPlaces<P: Ports> {
    ports: Arc<P>,
}

impl<P: Ports> BackupPlaces<P> {
    /// Creates the use case on top of the given ports.
    pub fn new(ports: Arc<P>) -> Self {
        Self { ports }
    }

    /// Every place sorted by name, with its plans, where it is and how much room it has.
    pub async fn overview(&self) -> Result<Vec<PlaceOverview>, RepositoryError> {
        let mut places = self.ports.backup_places().list().await?;
        places.sort_by_key(|place| place.name().case_insensitive_key());
        let destination_groups = self.ports.destination_groups().list().await?;
        let plans = self.ports.plans().list().await?;
        let mut overviews = Vec::new();
        for place in places {
            let mut used_by: Vec<Name> = plans
                .iter()
                .filter(|plan| {
                    destination_groups.iter().any(|group| {
                        group.id() == plan.destination_group_id() && group.targets_place(place.id())
                    })
                })
                .map(|plan| plan.name().clone())
                .collect();
            used_by.sort();
            let root = place_root(self.ports.as_ref(), &place).await;
            let (free_space_in_bytes, capabilities) = match &root {
                Some(root) => {
                    let file_system = self.ports.file_system();
                    (
                        file_system.free_space_in_bytes(root).await.ok(),
                        file_system.destination_capabilities(root).await.ok(),
                    )
                }
                None => (None, None),
            };
            overviews.push(PlaceOverview {
                place,
                used_by,
                root,
                free_space_in_bytes,
                capabilities,
            });
        }
        Ok(overviews)
    }
}

/// Where the place is right now: the folder if it exists, or where the drive is mounted.
///
/// A folder must exist, so a share that isn't mounted doesn't fill the local disk.
pub(crate) async fn place_root<P: Ports>(ports: &P, place: &BackupPlace) -> Option<AbsolutePath> {
    match place.kind() {
        PlaceKind::Folder { path } => {
            ports.file_system().list_directory_names(path).await.ok()?;
            Some(path.clone())
        }
        PlaceKind::UsbDrive => mounted_drive(ports, place.id()).await,
    }
}

/// Where the drive whose marker holds `place_id` is mounted, if it is plugged in.
async fn mounted_drive<P: Ports>(ports: &P, place_id: BackupPlaceId) -> Option<AbsolutePath> {
    for volume in ports.mounted_volumes().list().await {
        let marker = ports
            .file_system()
            .read_text_file(&marker_file_on(&volume.mount_path))
            .await;
        if let Ok(marker) = marker
            && Marker::parse(&marker).is_ok_and(|marker| marker.place_id == place_id)
        {
            return Some(volume.mount_path);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::mounted_volumes::MountedVolume;
    use crate::ports::repository::Repository;
    use crate::testing::in_memory_file_system::InMemoryFileSystem;
    use crate::testing::in_memory_ports::InMemoryPorts;
    use crate::testing::paths::{absolute_path, at_second};
    use crate::testing::places::{drive_place, drive_place_id, folder_place};
    use crate::testing::stored_plan::StoredPlan;

    fn ports() -> Arc<InMemoryPorts> {
        Arc::new(InMemoryPorts::starting_at(
            "2026-05-12T10:00[Europe/Berlin]".parse().unwrap(),
        ))
    }

    fn plug_in_drive(ports: &InMemoryPorts, drive: u128, mount_path: &str) {
        ports.file_system.add_file(
            &marker_file_on(&absolute_path(mount_path)),
            Marker {
                place_id: drive_place_id(drive),
            }
            .to_file_contents()
            .as_bytes(),
            at_second(0),
        );
        ports.mounted_volumes.mount(MountedVolume {
            mount_path: absolute_path(mount_path),
            label: "STICK".to_string(),
            could_be_external: true,
        });
    }

    async fn overview(ports: &Arc<InMemoryPorts>) -> Vec<PlaceOverview> {
        BackupPlaces::new(Arc::clone(ports))
            .overview()
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn should_list_every_place_by_name_with_the_plans_backing_up_into_it() {
        let ports = ports();
        StoredPlan::default()
            .numbered(1)
            .to(&["/mnt/nas"])
            .store(&ports)
            .await;
        ports.backup_places.save(&drive_place(7)).await.unwrap();

        let places = overview(&ports).await;

        let names: Vec<(&str, Vec<Name>)> = places
            .iter()
            .map(|overview| (overview.place.name().as_str(), overview.used_by.clone()))
            .collect();
        assert_eq!(
            names,
            vec![
                ("/mnt/nas", vec![Name::new("Plan 1").unwrap()]),
                ("Drive 7", Vec::new()),
            ]
        );
    }

    #[tokio::test]
    async fn should_show_where_a_reachable_folder_is_with_its_free_space() {
        let ports = ports();
        ports
            .backup_places
            .save(&folder_place("/mnt/nas"))
            .await
            .unwrap();
        ports.file_system.add_directory(&absolute_path("/mnt/nas"));
        ports.file_system.set_free_space_in_bytes(5_000);

        let places = overview(&ports).await;

        assert_eq!(places[0].root, Some(absolute_path("/mnt/nas")));
        assert_eq!(places[0].free_space_in_bytes, Some(5_000));
        assert_eq!(
            places[0].capabilities,
            Some(InMemoryFileSystem::FULL_FEATURED)
        );
    }

    #[tokio::test]
    async fn should_show_a_missing_folder_as_not_reachable() {
        let ports = ports();
        ports
            .backup_places
            .save(&folder_place("/mnt/nas"))
            .await
            .unwrap();

        let places = overview(&ports).await;

        assert_eq!(places[0].root, None);
        assert_eq!(places[0].free_space_in_bytes, None);
        assert_eq!(places[0].capabilities, None);
    }

    #[tokio::test]
    async fn should_find_a_drive_wherever_it_is_plugged_in() {
        let ports = ports();
        ports.backup_places.save(&drive_place(7)).await.unwrap();
        ports.backup_places.save(&drive_place(8)).await.unwrap();
        plug_in_drive(&ports, 7, "/media/stick");
        let fat32 = DestinationCapabilities {
            supports_hard_links: false,
            supports_symbolic_links: false,
            maximum_file_size_in_bytes: Some(4_294_967_295),
        };
        ports
            .file_system
            .set_capabilities(&absolute_path("/media/stick"), fat32);

        let places = overview(&ports).await;

        assert_eq!(places[0].root, Some(absolute_path("/media/stick")));
        assert_eq!(places[0].capabilities, Some(fat32));
        assert_eq!(places[1].root, None, "drive 8 is not plugged in");
        assert!(matches!(places[1].place.kind(), PlaceKind::UsbDrive));
    }
}
