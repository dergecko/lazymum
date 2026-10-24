//! Queries on the backup history.

use std::future::Future;
use std::num::NonZeroU32;

use domain::configuration::destination_group::Destination;
use domain::ids::BackupPlanId;
use domain::run::execution_record::ExecutionRecord;

use crate::ports::repository::{Repository, RepositoryError};

/// One page of a list, counted from zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    /// Which page, starting at 0.
    pub number: u32,
    /// Entries per page.
    pub size: NonZeroU32,
}

/// Stores [`ExecutionRecord`]s and answers the questions History and the engine ask about them.
pub trait HistoryRepository: Repository<ExecutionRecord> {
    /// Records of one plan, newest start first.
    fn list_for_plan(
        &self,
        plan_id: BackupPlanId,
        page: Page,
    ) -> impl Future<Output = Result<Vec<ExecutionRecord>, RepositoryError>> + Send;

    /// Records that never finished, e.g. because the app was closed during the run.
    fn unfinished_records(
        &self,
    ) -> impl Future<Output = Result<Vec<ExecutionRecord>, RepositoryError>> + Send;

    /// The record that started last for this plan and destination.
    fn latest_for_destination(
        &self,
        plan_id: BackupPlanId,
        destination: &Destination,
    ) -> impl Future<Output = Result<Option<ExecutionRecord>, RepositoryError>> + Send;
}
