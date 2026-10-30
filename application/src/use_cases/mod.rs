//! What the user can do, each use case working on domain aggregates through the ports.

pub mod backup_places;
pub mod backup_run;
pub mod configuration;
pub mod drives;
pub mod interrupted_runs;
pub mod plans_on_place;
pub mod scheduled_runs;
pub mod this_computer;

use std::num::NonZeroU32;

use domain::ids::BackupPlanId;
use domain::run::execution_record::ExecutionRecord;

use crate::ports::history_repository::{HistoryRepository, Page};
use crate::ports::repository::{Aggregate, Repository, RepositoryError};

/// Records read at once when looking back through a plan's history.
pub(crate) const HISTORY_PAGE_SIZE: NonZeroU32 = NonZeroU32::new(50).expect("50 is not zero");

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

/// What `pick` finds in the newest record of the plan it finds anything in, page by page.
pub(crate) async fn newest_in_history<T>(
    history: &impl HistoryRepository,
    plan_id: BackupPlanId,
    pick: impl Fn(&ExecutionRecord) -> Option<T>,
) -> Result<Option<T>, RepositoryError> {
    for number in 0.. {
        let page = Page {
            number,
            size: HISTORY_PAGE_SIZE,
        };
        let records = history.list_for_plan(plan_id, page).await?;
        if let Some(found) = records.iter().find_map(&pick) {
            return Ok(Some(found));
        }
        if records.len() < HISTORY_PAGE_SIZE.get() as usize {
            break;
        }
    }
    Ok(None)
}

/// The kinds of stored items a use case can look for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityKind {
    /// A backup place.
    BackupPlace,
    /// A backup plan.
    Plan,
}
