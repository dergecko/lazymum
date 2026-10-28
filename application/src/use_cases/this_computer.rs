//! Which computer lazymum runs on, so snapshots on a shared place tell computers apart.

use std::sync::Arc;

use domain::computer::Computer;
use domain::ids::ComputerId;

use crate::ports::Ports;
use crate::ports::id_generator::IdGenerator;
use crate::ports::repository::RepositoryError;
use crate::ports::this_computer::{ComputerIdRepository, HostName};

/// Tells this computer's id and name.
pub struct ThisComputer<P: Ports> {
    ports: Arc<P>,
}

impl<P: Ports> ThisComputer<P> {
    /// Creates the use case on top of the given ports.
    pub fn new(ports: Arc<P>) -> Self {
        Self { ports }
    }

    /// This computer, with an id created on first use and kept from then on.
    pub async fn identify(&self) -> Result<Computer, RepositoryError> {
        let id = match self.ports.computer_ids().load().await? {
            Some(id) => id,
            None => {
                let id = ComputerId::from_uuid(self.ports.id_generator().new_uuid());
                self.ports.computer_ids().save(id).await?;
                id
            }
        };
        let host_name = self.ports.host_name().host_name();
        Ok(Computer::named_after_host(id, host_name.as_deref()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::in_memory_ports::InMemoryPorts;

    fn fixture() -> (Arc<InMemoryPorts>, ThisComputer<InMemoryPorts>) {
        let ports = Arc::new(InMemoryPorts::starting_at(
            "2026-05-12T10:00[Europe/Berlin]".parse().unwrap(),
        ));
        (ports.clone(), ThisComputer::new(ports))
    }

    #[tokio::test]
    async fn should_keep_the_id_created_on_first_use() {
        let (ports, this_computer) = fixture();

        let first = this_computer.identify().await.unwrap();
        let second = this_computer.identify().await.unwrap();

        assert_eq!(first.id, second.id);
        assert_eq!(ports.computer_ids.load().await.unwrap(), Some(first.id));
    }

    #[tokio::test]
    async fn should_follow_a_renamed_host_with_the_same_id() {
        let (ports, this_computer) = fixture();
        let before = this_computer.identify().await.unwrap();

        ports.host_name.set(Some("desktop"));
        let after = this_computer.identify().await.unwrap();

        assert_eq!(before.name.as_str(), "laptop");
        assert_eq!(after.name.as_str(), "desktop");
        assert_eq!(after.id, before.id);
    }
}
