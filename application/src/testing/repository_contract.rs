//! Behavior every [`Repository`] implementation must show, shared by fakes and real adapters.

use std::fmt::Debug;

use crate::ports::repository::{Aggregate, Repository};

/// Runs all contract checks, each on a fresh repository.
///
/// `first` and `first_changed` share an id, `second` has a different one.
pub async fn check_repository_contract<T, R>(
    create_repository: impl AsyncFn() -> R,
    first: T,
    second: T,
    first_changed: T,
) where
    T: Aggregate + PartialEq + Debug,
    R: Repository<T>,
{
    assert_eq!(
        first.id(),
        first_changed.id(),
        "`first_changed` must share the id of `first`"
    );
    assert_ne!(first.id(), second.id(), "`second` must have its own id");

    should_find_saved_aggregate(&create_repository().await, &first).await;
    should_find_nothing_for_unknown_id(&create_repository().await, &first).await;
    should_replace_aggregate_with_the_same_id(&create_repository().await, &first, &first_changed)
        .await;
    should_list_all_saved_aggregates(&create_repository().await, &first, &second).await;
    should_delete_only_the_given_aggregate(&create_repository().await, &first, &second).await;
    should_accept_deleting_an_unknown_id(&create_repository().await, &first).await;
}

async fn should_find_saved_aggregate<T, R>(repository: &R, aggregate: &T)
where
    T: Aggregate + PartialEq + Debug,
    R: Repository<T>,
{
    repository.save(aggregate).await.unwrap();

    assert_eq!(
        repository.find(aggregate.id()).await.unwrap().as_ref(),
        Some(aggregate)
    );
}

async fn should_find_nothing_for_unknown_id<T, R>(repository: &R, aggregate: &T)
where
    T: Aggregate + PartialEq + Debug,
    R: Repository<T>,
{
    assert_eq!(repository.find(aggregate.id()).await.unwrap(), None);
}

async fn should_replace_aggregate_with_the_same_id<T, R>(repository: &R, original: &T, changed: &T)
where
    T: Aggregate + PartialEq + Debug,
    R: Repository<T>,
{
    repository.save(original).await.unwrap();
    repository.save(changed).await.unwrap();

    assert_eq!(
        repository.find(original.id()).await.unwrap().as_ref(),
        Some(changed)
    );
    assert_eq!(repository.list().await.unwrap().len(), 1);
}

async fn should_list_all_saved_aggregates<T, R>(repository: &R, first: &T, second: &T)
where
    T: Aggregate + PartialEq + Debug,
    R: Repository<T>,
{
    repository.save(second).await.unwrap();
    repository.save(first).await.unwrap();

    let mut listed = repository.list().await.unwrap();
    listed.sort_by_key(|aggregate| aggregate.id());
    let mut expected = vec![first.clone(), second.clone()];
    expected.sort_by_key(|aggregate| aggregate.id());
    assert_eq!(listed, expected);
}

async fn should_delete_only_the_given_aggregate<T, R>(repository: &R, first: &T, second: &T)
where
    T: Aggregate + PartialEq + Debug,
    R: Repository<T>,
{
    repository.save(first).await.unwrap();
    repository.save(second).await.unwrap();

    repository.delete(first.id()).await.unwrap();

    assert_eq!(repository.find(first.id()).await.unwrap(), None);
    assert_eq!(
        repository.find(second.id()).await.unwrap().as_ref(),
        Some(second)
    );
}

async fn should_accept_deleting_an_unknown_id<T, R>(repository: &R, aggregate: &T)
where
    T: Aggregate + PartialEq + Debug,
    R: Repository<T>,
{
    assert_eq!(repository.delete(aggregate.id()).await, Ok(()));
}
