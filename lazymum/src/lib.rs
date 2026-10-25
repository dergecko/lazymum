//! Composition root: wires the real adapters to the engine, for the binary and the end-to-end tests.

pub mod settings;
pub mod ui_connection;

use application::ports::Ports;
use infrastructure::file_system::LocalFileSystem;
use infrastructure::sqlite::SqliteDatabase;
use infrastructure::system::{SystemClock, UuidGenerator};

/// The real adapters behind every port.
#[derive(Debug, Clone)]
pub struct LocalPorts {
    database: SqliteDatabase,
    file_system: LocalFileSystem,
    clock: SystemClock,
    id_generator: UuidGenerator,
}

impl LocalPorts {
    /// The local file system, the system clock and random ids, with everything stored in `database`.
    pub fn new(database: SqliteDatabase) -> Self {
        Self {
            database,
            file_system: LocalFileSystem,
            clock: SystemClock,
            id_generator: UuidGenerator,
        }
    }
}

impl Ports for LocalPorts {
    type SourceGroups = SqliteDatabase;
    type DestinationGroups = SqliteDatabase;
    type Plans = SqliteDatabase;
    type History = SqliteDatabase;
    type FileSystem = LocalFileSystem;
    type Clock = SystemClock;
    type IdGenerator = UuidGenerator;

    fn source_groups(&self) -> &SqliteDatabase {
        &self.database
    }

    fn destination_groups(&self) -> &SqliteDatabase {
        &self.database
    }

    fn plans(&self) -> &SqliteDatabase {
        &self.database
    }

    fn history(&self) -> &SqliteDatabase {
        &self.database
    }

    fn file_system(&self) -> &LocalFileSystem {
        &self.file_system
    }

    fn clock(&self) -> &SystemClock {
        &self.clock
    }

    fn id_generator(&self) -> &UuidGenerator {
        &self.id_generator
    }
}
