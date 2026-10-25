//! A repository keeping aggregates in memory.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::future::{Future, ready};
use std::sync::Mutex;

use domain::configuration::destination_group::Destination;
use domain::ids::BackupPlanId;
use domain::run::execution_record::ExecutionRecord;

use crate::ports::history_repository::{HistoryRepository, Page};
use crate::ports::repository::{Aggregate, Repository, RepositoryError};

/// A [`Repository`] backed by a map, for tests.
#[derive(Debug)]
pub struct InMemoryRepository<T: Aggregate> {
    aggregates: Mutex<BTreeMap<T::Id, T>>,
    next_save_error: Mutex<Option<RepositoryError>>,
}

impl<T: Aggregate> Default for InMemoryRepository<T> {
    fn default() -> Self {
        Self {
            aggregates: Mutex::new(BTreeMap::new()),
            next_save_error: Mutex::new(None),
        }
    }
}

impl<T: Aggregate> InMemoryRepository<T> {
    /// Makes the next save fail with `error` without storing anything, e.g. to test a rollback.
    pub fn fail_next_save(&self, error: RepositoryError) {
        *self.next_save_error.lock().unwrap() = Some(error);
    }
}

impl<T: Aggregate> Repository<T> for InMemoryRepository<T> {
    fn save(&self, aggregate: &T) -> impl Future<Output = Result<(), RepositoryError>> + Send {
        if let Some(error) = self.next_save_error.lock().unwrap().take() {
            return ready(Err(error));
        }
        self.aggregates
            .lock()
            .unwrap()
            .insert(aggregate.id(), aggregate.clone());
        ready(Ok(()))
    }

    fn find(&self, id: T::Id) -> impl Future<Output = Result<Option<T>, RepositoryError>> + Send {
        ready(Ok(self.aggregates.lock().unwrap().get(&id).cloned()))
    }

    fn list(&self) -> impl Future<Output = Result<Vec<T>, RepositoryError>> + Send {
        ready(Ok(self
            .aggregates
            .lock()
            .unwrap()
            .values()
            .cloned()
            .collect()))
    }

    fn delete(&self, id: T::Id) -> impl Future<Output = Result<(), RepositoryError>> + Send {
        self.aggregates.lock().unwrap().remove(&id);
        ready(Ok(()))
    }
}

impl HistoryRepository for InMemoryRepository<ExecutionRecord> {
    fn list_for_plan(
        &self,
        plan_id: BackupPlanId,
        page: Page,
    ) -> impl Future<Output = Result<Vec<ExecutionRecord>, RepositoryError>> + Send {
        let mut records: Vec<ExecutionRecord> = self
            .aggregates
            .lock()
            .unwrap()
            .values()
            .filter(|record| record.plan_id() == plan_id)
            .cloned()
            .collect();
        records.sort_by_key(|record| Reverse((record.started_at(), record.id())));
        let page_size = page.size.get() as usize;
        let skipped = (page.number as usize).saturating_mul(page_size);
        ready(Ok(records
            .into_iter()
            .skip(skipped)
            .take(page_size)
            .collect()))
    }

    fn unfinished_records(
        &self,
    ) -> impl Future<Output = Result<Vec<ExecutionRecord>, RepositoryError>> + Send {
        let records = self
            .aggregates
            .lock()
            .unwrap()
            .values()
            .filter(|record| record.finished_at().is_none())
            .cloned()
            .collect();
        ready(Ok(records))
    }

    fn latest_for_destination(
        &self,
        plan_id: BackupPlanId,
        destination: &Destination,
    ) -> impl Future<Output = Result<Option<ExecutionRecord>, RepositoryError>> + Send {
        let latest = self
            .aggregates
            .lock()
            .unwrap()
            .values()
            .filter(|record| {
                record.plan_id() == plan_id && record.destination() == Some(destination)
            })
            .max_by_key(|record| (record.started_at(), record.id()))
            .cloned();
        ready(Ok(latest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::history_repository_contract::check_history_repository_contract;
    use crate::testing::paths::absolute_path;
    use crate::testing::repository_contract::check_repository_contract;

    use domain::configuration::source_group::SourceGroup;
    use domain::ids::SourceGroupId;
    use domain::name::Name;
    use uuid::Uuid;

    fn source_group(id: u128, name: &str) -> SourceGroup {
        SourceGroup::new(
            SourceGroupId::from_uuid(Uuid::from_u128(id)),
            Name::new(name).unwrap(),
            vec![absolute_path("/home/anna")],
        )
        .unwrap()
    }

    #[tokio::test]
    async fn should_satisfy_the_repository_contract() {
        check_repository_contract(
            async || InMemoryRepository::default(),
            source_group(1, "Documents"),
            source_group(2, "Photos"),
            source_group(1, "Documents renamed"),
        )
        .await;
    }

    #[tokio::test]
    async fn should_fail_only_the_next_save_when_told_to() {
        let repository = InMemoryRepository::default();
        repository.fail_next_save(RepositoryError::Unavailable("disk full".to_string()));

        let failed = repository.save(&source_group(1, "Documents")).await;
        let succeeded = repository.save(&source_group(2, "Photos")).await;

        assert_eq!(
            failed,
            Err(RepositoryError::Unavailable("disk full".to_string()))
        );
        assert_eq!(succeeded, Ok(()));
        assert_eq!(repository.list().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn should_satisfy_the_history_repository_contract() {
        check_history_repository_contract(async || InMemoryRepository::default()).await;
    }
}
