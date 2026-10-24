//! A repository keeping aggregates in memory.

use std::collections::BTreeMap;
use std::future::{Future, ready};
use std::sync::Mutex;

use crate::ports::repository::{Aggregate, Repository, RepositoryError};

/// A [`Repository`] backed by a map, for tests.
#[derive(Debug)]
pub struct InMemoryRepository<T: Aggregate> {
    aggregates: Mutex<BTreeMap<T::Id, T>>,
}

impl<T: Aggregate> Default for InMemoryRepository<T> {
    fn default() -> Self {
        Self {
            aggregates: Mutex::new(BTreeMap::new()),
        }
    }
}

impl<T: Aggregate> Repository<T> for InMemoryRepository<T> {
    fn save(&self, aggregate: &T) -> impl Future<Output = Result<(), RepositoryError>> + Send {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::repository_contract::check_repository_contract;
    use domain::absolute_path::AbsolutePath;
    use domain::ids::SourceGroupId;
    use domain::name::Name;
    use domain::source_group::SourceGroup;
    use uuid::Uuid;

    fn source_group(id: u128, name: &str) -> SourceGroup {
        let folder = if cfg!(windows) {
            "C:/home/anna"
        } else {
            "/home/anna"
        };
        SourceGroup::new(
            SourceGroupId::from_uuid(Uuid::from_u128(id)),
            Name::new(name).unwrap(),
            vec![AbsolutePath::new(folder).unwrap()],
        )
        .unwrap()
    }

    #[tokio::test]
    async fn should_satisfy_the_repository_contract() {
        check_repository_contract(
            InMemoryRepository::default,
            source_group(1, "Documents"),
            source_group(2, "Photos"),
            source_group(1, "Documents renamed"),
        )
        .await;
    }
}
