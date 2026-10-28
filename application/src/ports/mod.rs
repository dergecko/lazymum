//! Traits the application needs from the outside world, implemented by infrastructure adapters.
//!
//! Infrastructure may only use this module and `testing`.
//! If the compiler should enforce that boundary, these ports can move into their own `ports` crate.

pub mod autostart;
pub mod clock;
pub mod file_system;
pub mod history_repository;
pub mod id_generator;
pub mod mounted_volumes;
pub mod preferences_repository;
pub mod repository;
pub mod this_computer;

use domain::configuration::backup_place::BackupPlace;
use domain::configuration::backup_plan::BackupPlan;
use domain::configuration::destination_group::DestinationGroup;
use domain::configuration::source_group::SourceGroup;

use crate::ports::autostart::Autostart;
use crate::ports::clock::Clock;
use crate::ports::file_system::FileSystem;
use crate::ports::history_repository::HistoryRepository;
use crate::ports::id_generator::IdGenerator;
use crate::ports::mounted_volumes::MountedVolumes;
use crate::ports::preferences_repository::PreferencesRepository;
use crate::ports::repository::Repository;
use crate::ports::this_computer::{ComputerIdRepository, HostName};

/// All ports the use cases work with, bundled so use cases take a single type parameter.
pub trait Ports: Send + Sync + 'static {
    /// Storage of source groups.
    type SourceGroups: Repository<SourceGroup>;
    /// Storage of destination groups.
    type DestinationGroups: Repository<DestinationGroup>;
    /// Storage of backup plans.
    type Plans: Repository<BackupPlan>;
    /// Storage of the backup places, folders and registered USB drives.
    type BackupPlaces: Repository<BackupPlace>;
    /// Storage of the backup history.
    type History: HistoryRepository;
    /// Storage of the user's preferences.
    type Preferences: PreferencesRepository;
    /// Reading sources and writing snapshots.
    type FileSystem: FileSystem;
    /// The current time.
    type Clock: Clock;
    /// New ids.
    type IdGenerator: IdGenerator;
    /// The drives mounted right now.
    type MountedVolumes: MountedVolumes;
    /// Starting lazymum at login.
    type Autostart: Autostart;
    /// Storage of this computer's id.
    type ComputerIds: ComputerIdRepository;
    /// This computer's name.
    type HostName: HostName;

    /// Storage of source groups.
    fn source_groups(&self) -> &Self::SourceGroups;
    /// Storage of destination groups.
    fn destination_groups(&self) -> &Self::DestinationGroups;
    /// Storage of backup plans.
    fn plans(&self) -> &Self::Plans;
    /// Storage of the backup places, folders and registered USB drives.
    fn backup_places(&self) -> &Self::BackupPlaces;
    /// Storage of the backup history.
    fn history(&self) -> &Self::History;
    /// Storage of the user's preferences.
    fn preferences(&self) -> &Self::Preferences;
    /// Reading sources and writing snapshots.
    fn file_system(&self) -> &Self::FileSystem;
    /// The current time.
    fn clock(&self) -> &Self::Clock;
    /// New ids.
    fn id_generator(&self) -> &Self::IdGenerator;
    /// The drives mounted right now.
    fn mounted_volumes(&self) -> &Self::MountedVolumes;
    /// Starting lazymum at login.
    fn autostart(&self) -> &Self::Autostart;
    /// Storage of this computer's id.
    fn computer_ids(&self) -> &Self::ComputerIds;
    /// This computer's name.
    fn host_name(&self) -> &Self::HostName;
}
