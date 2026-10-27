//! Storage of aggregates.

use std::fmt::Debug;
use std::future::Future;

use domain::configuration::backup_place::BackupPlace;
use domain::configuration::backup_plan::BackupPlan;
use domain::configuration::destination_group::DestinationGroup;
use domain::configuration::source_group::SourceGroup;
use domain::ids::{
    BackupPlaceId, BackupPlanId, DestinationGroupId, ExecutionRecordId, SourceGroupId,
};
use domain::run::execution_record::ExecutionRecord;

/// An entity stored and loaded as a whole, identified by its id.
pub trait Aggregate: Clone + Send + Sync + 'static {
    /// The id type of the aggregate.
    type Id: Copy + Ord + Debug + Send + Sync + 'static;

    /// The aggregate's id.
    fn id(&self) -> Self::Id;
}

/// Reasons storage access failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RepositoryError {
    /// The storage could not be reached, e.g. the database file is locked.
    #[error("storage is unavailable: {0}")]
    Unavailable(String),
    /// Stored data could not be turned back into an aggregate.
    #[error("stored data is corrupt: {0}")]
    Corrupt(String),
}

/// Saves, loads and deletes aggregates of one type.
pub trait Repository<T: Aggregate>: Send + Sync {
    /// Stores the aggregate, replacing any stored one with the same id.
    fn save(&self, aggregate: &T) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// The aggregate with the id, if stored.
    fn find(&self, id: T::Id) -> impl Future<Output = Result<Option<T>, RepositoryError>> + Send;

    /// All stored aggregates in no particular order.
    fn list(&self) -> impl Future<Output = Result<Vec<T>, RepositoryError>> + Send;

    /// Removes the aggregate. Deleting an unknown id is not an error.
    fn delete(&self, id: T::Id) -> impl Future<Output = Result<(), RepositoryError>> + Send;
}

macro_rules! impl_aggregate {
    ($aggregate:ty, $id:ty) => {
        impl Aggregate for $aggregate {
            type Id = $id;

            fn id(&self) -> Self::Id {
                <$aggregate>::id(self)
            }
        }
    };
}

impl_aggregate!(SourceGroup, SourceGroupId);
impl_aggregate!(DestinationGroup, DestinationGroupId);
impl_aggregate!(BackupPlan, BackupPlanId);
impl_aggregate!(BackupPlace, BackupPlaceId);
impl_aggregate!(ExecutionRecord, ExecutionRecordId);
