//! Telling this computer apart from others that back up to the same place.

use std::future::Future;

use domain::ids::ComputerId;

use crate::ports::repository::RepositoryError;

/// Keeps this computer's id, created once on first use.
pub trait ComputerIdRepository: Send + Sync {
    /// The stored id, `None` before one was saved.
    fn load(&self) -> impl Future<Output = Result<Option<ComputerId>, RepositoryError>> + Send;

    /// Stores the id, replacing a stored one.
    fn save(&self, id: ComputerId) -> impl Future<Output = Result<(), RepositoryError>> + Send;
}

/// The name the operating system gives this computer.
pub trait HostName: Send + Sync {
    /// The host name, `None` if the system has none or it isn't readable text.
    fn host_name(&self) -> Option<String>;
}
