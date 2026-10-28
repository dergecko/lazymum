//! What the user can do, each use case working on domain aggregates through the ports.

pub mod backup_places;
pub mod backup_run;
pub mod configuration;
pub mod drives;
pub mod interrupted_runs;
pub mod plans_on_place;
pub mod scheduled_runs;
pub mod this_computer;

use crate::ports::repository::{Aggregate, Repository, RepositoryError};

/// A stored item a use case needs is missing, or the storage failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LookupError {
    /// No item of this kind has the id.
    #[error("{0:?} not found")]
    NotFound(EntityKind),
    /// The storage failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// The stored aggregate with the id, or `NotFound`.
pub(crate) async fn find_existing<T: Aggregate>(
    repository: &impl Repository<T>,
    id: T::Id,
    kind: EntityKind,
) -> Result<T, LookupError> {
    repository
        .find(id)
        .await?
        .ok_or(LookupError::NotFound(kind))
}

/// The kinds of stored items a use case can look for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityKind {
    /// A source group.
    SourceGroup,
    /// A destination group.
    DestinationGroup,
    /// A backup place.
    BackupPlace,
    /// A backup plan.
    Plan,
}
