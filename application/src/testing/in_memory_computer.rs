//! This computer's id and name in memory.

use std::future::{Future, ready};
use std::sync::Mutex;

use domain::ids::ComputerId;

use crate::ports::repository::RepositoryError;
use crate::ports::this_computer::{ComputerIdRepository, HostName};

/// [`ComputerIdRepository`] in memory, for tests.
#[derive(Debug, Default)]
pub struct InMemoryComputerIds {
    id: Mutex<Option<ComputerId>>,
}

impl ComputerIdRepository for InMemoryComputerIds {
    fn load(&self) -> impl Future<Output = Result<Option<ComputerId>, RepositoryError>> + Send {
        ready(Ok(*self.id.lock().unwrap()))
    }

    fn save(&self, id: ComputerId) -> impl Future<Output = Result<(), RepositoryError>> + Send {
        *self.id.lock().unwrap() = Some(id);
        ready(Ok(()))
    }
}

/// [`HostName`] a test sets, `laptop` at first.
#[derive(Debug)]
pub struct FixedHostName {
    host_name: Mutex<Option<String>>,
}

impl FixedHostName {
    /// Changes the host name, `None` for a computer without one.
    pub fn set(&self, host_name: Option<&str>) {
        *self.host_name.lock().unwrap() = host_name.map(str::to_string);
    }
}

impl Default for FixedHostName {
    fn default() -> Self {
        Self {
            host_name: Mutex::new(Some("laptop".to_string())),
        }
    }
}

impl HostName for FixedHostName {
    fn host_name(&self) -> Option<String> {
        self.host_name.lock().unwrap().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::computer_id_repository_contract::check_computer_id_repository_contract;

    #[tokio::test]
    async fn should_satisfy_the_computer_id_repository_contract() {
        check_computer_id_repository_contract(async || InMemoryComputerIds::default()).await;
    }
}
