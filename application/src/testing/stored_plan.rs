//! Storing a plan with its backup places, for tests.

use std::num::NonZeroU8;

use domain::configuration::backup_place::BackupPlace;
use domain::configuration::backup_plan::{BackupPlan, PlanSettings, UsbTriggerMode};
use domain::configuration::destinations::{Destination, Destinations};
use domain::configuration::retention_policy::RetentionPolicy;
use domain::configuration::schedule::Schedule;
use domain::configuration::sources::Sources;
use domain::ids::BackupPlanId;
use domain::name::Name;
use uuid::Uuid;

use crate::ports::repository::Repository;
use crate::testing::in_memory_ports::InMemoryPorts;
use crate::testing::paths::absolute_path;
use crate::testing::places::{drive_destination, drive_place, folder_destination, folder_place};

/// A plan to store, by default "Daily" backing up `/home/anna` to `/mnt/nas` and keeping 3 versions.
///
/// The plan has id 300 unless told otherwise.
#[derive(Debug, Clone)]
pub struct StoredPlan {
    id: u128,
    name: String,
    source_folders: Vec<String>,
    destinations: Vec<Destination>,
    places: Vec<BackupPlace>,
    schedule: Option<Schedule>,
    versions_to_keep: u8,
    usb_trigger_mode: UsbTriggerMode,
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
            usb_trigger_mode: UsbTriggerMode::StartAtOnce,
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

    /// Uses this name.
    pub fn named(mut self, name: &str) -> Self {
        self.name = name.to_string();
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

    /// Does this when one of its drives is plugged in.
    pub fn on_plugged_in_drive(mut self, usb_trigger_mode: UsbTriggerMode) -> Self {
        self.usb_trigger_mode = usb_trigger_mode;
        self
    }

    /// Keeps this many snapshots.
    pub fn keeping(mut self, versions_to_keep: u8) -> Self {
        self.versions_to_keep = versions_to_keep;
        self
    }

    /// Saves the places and the plan in the fakes and returns the plan.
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
        let sources = Sources::new(
            self.source_folders
                .iter()
                .map(|folder| absolute_path(folder))
                .collect(),
        )
        .unwrap();
        let plan = BackupPlan::new(
            BackupPlanId::from_uuid(Uuid::from_u128(self.id)),
            Name::new(&self.name).unwrap(),
            sources,
            Destinations::new(self.destinations).unwrap(),
            PlanSettings {
                schedule: self.schedule,
                retention_policy: RetentionPolicy::new(
                    NonZeroU8::new(self.versions_to_keep).unwrap(),
                ),
                usb_trigger_mode: self.usb_trigger_mode,
            },
        );
        ports.plans.save(&plan).await.unwrap();
        plan
    }
}
