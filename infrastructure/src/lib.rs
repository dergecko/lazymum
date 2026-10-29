//! Adapters implementing the application ports: database, file system, operating system events.

pub mod autostart;
pub mod backup_metadata;
pub mod file_system;
pub mod mounted_volumes;
pub mod sqlite;
pub mod system;
