//! Use cases for backup plans.

use domain::ids::BackupPlanId;

use super::{Configuration, ConfigurationError};
use crate::ports::Ports;
use crate::ports::repository::Repository;
use crate::use_cases::{EntityKind, find_existing};

impl<P: Ports> Configuration<P> {
    /// Deletes a plan. Its history is kept.
    pub async fn delete_plan(&self, id: BackupPlanId) -> Result<(), ConfigurationError> {
        self.ports.plans().delete(id).await?;
        Ok(())
    }

    /// Lets schedules and USB triggers start the plan, or stops them from doing so.
    pub async fn set_plan_enabled(
        &self,
        id: BackupPlanId,
        is_enabled: bool,
    ) -> Result<(), ConfigurationError> {
        let mut plan = find_existing(self.ports.plans(), id, EntityKind::Plan).await?;
        if is_enabled {
            plan.enable();
        } else {
            plan.disable();
        }
        self.ports.plans().save(&plan).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::use_cases::configuration::test_support::Fixture;

    #[tokio::test]
    async fn should_delete_plan() {
        let fixture = Fixture::new();
        let id = fixture
            .store_plan(300, "Daily", &["/home/anna"], &["/mnt/nas"])
            .await;

        fixture.configuration.delete_plan(id).await.unwrap();

        assert_eq!(fixture.ports.plans.find(id).await.unwrap(), None);
    }

    #[tokio::test]
    async fn should_disable_and_enable_plan() {
        let fixture = Fixture::new();
        let id = fixture
            .store_plan(300, "Daily", &["/home/anna"], &["/mnt/nas"])
            .await;

        fixture
            .configuration
            .set_plan_enabled(id, false)
            .await
            .unwrap();
        let disabled = fixture.ports.plans.find(id).await.unwrap().unwrap();
        fixture
            .configuration
            .set_plan_enabled(id, true)
            .await
            .unwrap();
        let enabled = fixture.ports.plans.find(id).await.unwrap().unwrap();

        assert!(!disabled.is_enabled());
        assert!(enabled.is_enabled());
    }
}
