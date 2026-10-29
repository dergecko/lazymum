//! Composition root: wires the real adapters to the engine, for the binary and the end-to-end tests.

pub mod settings;
pub mod ui_connection;

use application::ports::Ports;
use infrastructure::autostart::SystemAutostart;
use infrastructure::backup_metadata::JsonBackupMetadata;
use infrastructure::file_system::LocalFileSystem;
use infrastructure::mounted_volumes::SystemMountedVolumes;
use infrastructure::sqlite::SqliteDatabase;
use infrastructure::system::{SystemClock, SystemHostName, UuidGenerator};

/// The real adapters behind every port.
#[derive(Debug, Clone)]
pub struct LocalPorts {
    database: SqliteDatabase,
    file_system: LocalFileSystem,
    backup_metadata: JsonBackupMetadata,
    clock: SystemClock,
    id_generator: UuidGenerator,
    mounted_volumes: SystemMountedVolumes,
    autostart: SystemAutostart,
    host_name: SystemHostName,
}

impl LocalPorts {
    /// The local file system, the system clock and random ids, with everything stored in `database`.
    pub fn new(database: SqliteDatabase) -> Self {
        Self {
            database,
            file_system: LocalFileSystem,
            backup_metadata: JsonBackupMetadata,
            clock: SystemClock,
            id_generator: UuidGenerator,
            mounted_volumes: SystemMountedVolumes,
            autostart: SystemAutostart::for_this_program(),
            host_name: SystemHostName,
        }
    }
}

impl Ports for LocalPorts {
    type Plans = SqliteDatabase;
    type BackupPlaces = SqliteDatabase;
    type History = SqliteDatabase;
    type Preferences = SqliteDatabase;
    type FileSystem = LocalFileSystem;
    type BackupMetadata = JsonBackupMetadata;
    type Clock = SystemClock;
    type IdGenerator = UuidGenerator;
    type MountedVolumes = SystemMountedVolumes;
    type Autostart = SystemAutostart;
    type ComputerIds = SqliteDatabase;
    type HostName = SystemHostName;

    fn plans(&self) -> &SqliteDatabase {
        &self.database
    }

    fn backup_places(&self) -> &SqliteDatabase {
        &self.database
    }

    fn history(&self) -> &SqliteDatabase {
        &self.database
    }

    fn preferences(&self) -> &SqliteDatabase {
        &self.database
    }

    fn file_system(&self) -> &LocalFileSystem {
        &self.file_system
    }

    fn backup_metadata(&self) -> &JsonBackupMetadata {
        &self.backup_metadata
    }

    fn clock(&self) -> &SystemClock {
        &self.clock
    }

    fn id_generator(&self) -> &UuidGenerator {
        &self.id_generator
    }

    fn mounted_volumes(&self) -> &SystemMountedVolumes {
        &self.mounted_volumes
    }

    fn autostart(&self) -> &SystemAutostart {
        &self.autostart
    }

    fn computer_ids(&self) -> &SqliteDatabase {
        &self.database
    }

    fn host_name(&self) -> &SystemHostName {
        &self.host_name
    }
}
