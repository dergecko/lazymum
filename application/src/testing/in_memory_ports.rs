//! All ports as fakes, for testing use cases.

use domain::configuration::backup_place::BackupPlace;
use domain::configuration::backup_plan::BackupPlan;
use domain::configuration::destination_group::DestinationGroup;
use domain::configuration::source_group::SourceGroup;
use domain::run::execution_record::ExecutionRecord;
use jiff::Zoned;

use crate::ports::Ports;
use crate::testing::fixed_clock::FixedClock;
use crate::testing::in_memory_autostart::InMemoryAutostart;
use crate::testing::in_memory_computer::{FixedHostName, InMemoryComputerIds};
use crate::testing::in_memory_file_system::InMemoryFileSystem;
use crate::testing::in_memory_mounted_volumes::InMemoryMountedVolumes;
use crate::testing::in_memory_preferences::InMemoryPreferences;
use crate::testing::in_memory_repository::InMemoryRepository;
use crate::testing::sequential_id_generator::SequentialIdGenerator;

/// [`Ports`] made of fakes that tests can set up and inspect directly.
#[derive(Debug)]
pub struct InMemoryPorts {
    /// Stored source groups.
    pub source_groups: InMemoryRepository<SourceGroup>,
    /// Stored destination groups.
    pub destination_groups: InMemoryRepository<DestinationGroup>,
    /// Stored plans.
    pub plans: InMemoryRepository<BackupPlan>,
    /// Backup places, folders and registered USB drives.
    pub backup_places: InMemoryRepository<BackupPlace>,
    /// Stored history.
    pub history: InMemoryRepository<ExecutionRecord>,
    /// Stored preferences.
    pub preferences: InMemoryPreferences,
    /// Files and folders.
    pub file_system: InMemoryFileSystem,
    /// The time, moved by the test.
    pub clock: FixedClock,
    /// Ids 1, 2, 3 and so on.
    pub id_generator: SequentialIdGenerator,
    /// Drives the test mounts and unmounts.
    pub mounted_volumes: InMemoryMountedVolumes,
    /// Starting at login, off at first.
    pub autostart: InMemoryAutostart,
    /// This computer's id, none at first.
    pub computer_ids: InMemoryComputerIds,
    /// This computer's name, `laptop` at first.
    pub host_name: FixedHostName,
}

impl InMemoryPorts {
    /// Empty fakes with the clock at `now`.
    pub fn starting_at(now: Zoned) -> Self {
        Self {
            source_groups: InMemoryRepository::default(),
            destination_groups: InMemoryRepository::default(),
            plans: InMemoryRepository::default(),
            backup_places: InMemoryRepository::default(),
            history: InMemoryRepository::default(),
            preferences: InMemoryPreferences::default(),
            file_system: InMemoryFileSystem::default(),
            clock: FixedClock::new(now),
            id_generator: SequentialIdGenerator::default(),
            mounted_volumes: InMemoryMountedVolumes::default(),
            autostart: InMemoryAutostart::default(),
            computer_ids: InMemoryComputerIds::default(),
            host_name: FixedHostName::default(),
        }
    }
}

impl Ports for InMemoryPorts {
    type SourceGroups = InMemoryRepository<SourceGroup>;
    type DestinationGroups = InMemoryRepository<DestinationGroup>;
    type Plans = InMemoryRepository<BackupPlan>;
    type BackupPlaces = InMemoryRepository<BackupPlace>;
    type History = InMemoryRepository<ExecutionRecord>;
    type Preferences = InMemoryPreferences;
    type FileSystem = InMemoryFileSystem;
    type Clock = FixedClock;
    type IdGenerator = SequentialIdGenerator;
    type MountedVolumes = InMemoryMountedVolumes;
    type Autostart = InMemoryAutostart;
    type ComputerIds = InMemoryComputerIds;
    type HostName = FixedHostName;

    fn source_groups(&self) -> &Self::SourceGroups {
        &self.source_groups
    }

    fn destination_groups(&self) -> &Self::DestinationGroups {
        &self.destination_groups
    }

    fn plans(&self) -> &Self::Plans {
        &self.plans
    }

    fn backup_places(&self) -> &Self::BackupPlaces {
        &self.backup_places
    }

    fn history(&self) -> &Self::History {
        &self.history
    }

    fn preferences(&self) -> &Self::Preferences {
        &self.preferences
    }

    fn file_system(&self) -> &Self::FileSystem {
        &self.file_system
    }

    fn clock(&self) -> &Self::Clock {
        &self.clock
    }

    fn id_generator(&self) -> &Self::IdGenerator {
        &self.id_generator
    }

    fn mounted_volumes(&self) -> &Self::MountedVolumes {
        &self.mounted_volumes
    }

    fn autostart(&self) -> &Self::Autostart {
        &self.autostart
    }

    fn computer_ids(&self) -> &Self::ComputerIds {
        &self.computer_ids
    }

    fn host_name(&self) -> &Self::HostName {
        &self.host_name
    }
}
