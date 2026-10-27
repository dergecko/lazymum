//! Storing a plan together with its source and destination groups, for tests.

use std::num::NonZeroU8;

use domain::configuration::backup_place::BackupPlace;
use domain::configuration::backup_plan::BackupPlan;
use domain::configuration::destination_group::{Destination, DestinationGroup};
use domain::configuration::retention_policy::RetentionPolicy;
use domain::configuration::schedule::Schedule;
use domain::configuration::source_group::SourceGroup;
use domain::ids::{BackupPlanId, DestinationGroupId, SourceGroupId};
use domain::name::Name;
use uuid::Uuid;

use crate::ports::repository::Repository;
use crate::testing::in_memory_ports::InMemoryPorts;
use crate::testing::paths::absolute_path;
use crate::testing::places::{drive_destination, drive_place, folder_destination, folder_place};

/// A plan to store, by default "Daily" backing up `/home/anna` to `/mnt/nas` and keeping 3 versions.
///
/// Its groups always have the ids 100 and 200, the plan has id 300 unless told otherwise.
#[derive(Debug, Clone)]
pub struct StoredPlan {
    id: u128,
    name: String,
    source_folders: Vec<String>,
    destinations: Vec<Destination>,
    places: Vec<BackupPlace>,
    schedule: Option<Schedule>,
    versions_to_keep: u8,
}

impl Default for StoredPlan {
    fn default() -> Self {
        Self {
            id: 300,
            name: "Daily".to_string(),
            source_folders: vec!["/home/anna".to_string()],
            destinations: vec![folder_destination("/mnt/nas")],
            places: vec![folder_place("/mnt/nas")],
            schedule: None,
            versions_to_keep: 3,
        }
    }
}

impl StoredPlan {
    /// Uses `id` as the plan's id and "Plan `id`" as its name.
    pub fn numbered(mut self, id: u128) -> Self {
        self.id = id;
        self.name = format!("Plan {id}");
        self
    }

    /// Backs up these folders, written Unix style.
    pub fn backing_up(mut self, source_folders: &[&str]) -> Self {
        self.source_folders = source_folders
            .iter()
            .map(|folder| folder.to_string())
            .collect();
        self
    }

    /// Backs up to these local folders, written Unix style.
    pub fn to(mut self, destination_folders: &[&str]) -> Self {
        self.destinations = destination_folders
            .iter()
            .map(|folder| folder_destination(folder))
            .collect();
        self.places = destination_folders
            .iter()
            .map(|folder| folder_place(folder))
            .collect();
        self
    }

    /// Backs up only to the registered drive `device_id`, into `subfolder` if given.
    pub fn to_drive(mut self, device_id: u128, subfolder: Option<&str>) -> Self {
        self.destinations.clear();
        self.places.clear();
        self.also_to_drive(device_id, subfolder)
    }

    /// Backs up to the registered drive `device_id` as well, into `subfolder` if given.
    pub fn also_to_drive(mut self, device_id: u128, subfolder: Option<&str>) -> Self {
        self.destinations
            .push(drive_destination(device_id, subfolder));
        self.places.push(drive_place(device_id));
        self
    }

    /// Runs on this schedule.
    pub fn scheduled(mut self, schedule: Option<Schedule>) -> Self {
        self.schedule = schedule;
        self
    }

    /// Keeps this many snapshots.
    pub fn keeping(mut self, versions_to_keep: u8) -> Self {
        self.versions_to_keep = versions_to_keep;
        self
    }

    /// Saves the places, the groups and the plan in the fakes and returns the plan.
    pub async fn store(self, ports: &InMemoryPorts) -> BackupPlan {
        // A place stored before, like a drive registered under its own name, stays as it is.
        for place in &self.places {
            if ports
                .backup_places
                .find(place.id())
                .await
                .unwrap()
                .is_none()
            {
                ports.backup_places.save(place).await.unwrap();
            }
        }
        let source_group = SourceGroup::new(
            SourceGroupId::from_uuid(Uuid::from_u128(100)),
            Name::new("Home").unwrap(),
            self.source_folders
                .iter()
                .map(|folder| absolute_path(folder))
                .collect(),
        )
        .unwrap();
        let destination_group = DestinationGroup::new(
            DestinationGroupId::from_uuid(Uuid::from_u128(200)),
            Name::new("Backups").unwrap(),
            self.destinations,
        )
        .unwrap();
        let plan = BackupPlan::new(
            BackupPlanId::from_uuid(Uuid::from_u128(self.id)),
            Name::new(&self.name).unwrap(),
            source_group.id(),
            destination_group.id(),
            self.schedule,
            RetentionPolicy::new(NonZeroU8::new(self.versions_to_keep).unwrap()),
        );
        ports.source_groups.save(&source_group).await.unwrap();
        ports
            .destination_groups
            .save(&destination_group)
            .await
            .unwrap();
        ports.plans.save(&plan).await.unwrap();
        plan
    }
}
