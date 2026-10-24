//! Closing runs that never finished because the app was closed, crashed or the computer shut down.

use std::sync::Arc;

use domain::run::execution_record::{ExecutionRecord, RunOutcome, RunStatistics};

use crate::ports::Ports;
use crate::ports::clock::Clock;
use crate::ports::history_repository::HistoryRepository;
use crate::ports::repository::{Repository, RepositoryError};

/// Finishes runs left open by an earlier session, so History never shows them as running forever.
pub struct InterruptedRuns<P: Ports> {
    ports: Arc<P>,
}

impl<P: Ports> InterruptedRuns<P> {
    /// Creates the use case on top of the given ports.
    pub fn new(ports: Arc<P>) -> Self {
        Self { ports }
    }

    /// Marks every unfinished record as `Interrupted` and returns them. Their unfinished snapshots stay resumable.
    pub async fn mark_interrupted_runs(&self) -> Result<Vec<ExecutionRecord>, RepositoryError> {
        let now = self.ports.clock().now().timestamp();
        let mut interrupted = Vec::new();
        for mut record in self.ports.history().unfinished_records().await? {
            let finished_at = now.max(record.started_at());
            // An unfinished record can always be finished once.
            let _ = record.finish(
                RunOutcome::Interrupted,
                RunStatistics::default(),
                finished_at,
            );
            self.ports.history().save(&record).await?;
            interrupted.push(record);
        }
        Ok(interrupted)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use domain::absolute_path::AbsolutePath;
    use domain::configuration::destination_group::Destination;
    use domain::ids::{BackupPlanId, ExecutionRecordId};
    use domain::run::execution_record::{ExecutionRecord, RunOutcome, RunStatistics, RunTrigger};
    use jiff::Timestamp;
    use uuid::Uuid;

    use super::*;
    use crate::testing::in_memory_ports::InMemoryPorts;

    const STARTUP: &str = "2026-05-12T10:00:00Z";

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    fn running_since(id: u128, started_at: &str) -> ExecutionRecord {
        let folder = if cfg!(windows) {
            "C:/mnt/nas"
        } else {
            "/mnt/nas"
        };
        ExecutionRecord::start(
            ExecutionRecordId::from_uuid(Uuid::from_u128(id)),
            BackupPlanId::from_uuid(Uuid::from_u128(300)),
            Destination::LocalFolder {
                path: AbsolutePath::new(folder).unwrap(),
            },
            RunTrigger::Manual,
            at(started_at),
            None,
        )
    }

    fn fixture() -> (Arc<InMemoryPorts>, InterruptedRuns<InMemoryPorts>) {
        let ports = Arc::new(InMemoryPorts::starting_at(
            format!("{STARTUP}[UTC]").parse().unwrap(),
        ));
        let use_case = InterruptedRuns::new(Arc::clone(&ports));
        (ports, use_case)
    }

    #[tokio::test]
    async fn should_mark_unfinished_records_as_interrupted_at_startup_time() {
        let (ports, use_case) = fixture();
        let record = running_since(1, "2026-05-12T09:00:00Z");
        ports.history.save(&record).await.unwrap();

        let interrupted = use_case.mark_interrupted_runs().await.unwrap();

        let stored = ports.history.find(record.id()).await.unwrap().unwrap();
        assert_eq!(stored.outcome(), Some(&RunOutcome::Interrupted));
        assert_eq!(stored.finished_at(), Some(at(STARTUP)));
        assert_eq!(interrupted, vec![stored]);
    }

    #[tokio::test]
    async fn should_leave_finished_records_untouched() {
        let (ports, use_case) = fixture();
        let mut finished = running_since(1, "2026-05-12T08:00:00Z");
        finished
            .finish(
                RunOutcome::Success,
                RunStatistics::default(),
                at("2026-05-12T08:30:00Z"),
            )
            .unwrap();
        ports.history.save(&finished).await.unwrap();

        let interrupted = use_case.mark_interrupted_runs().await.unwrap();

        assert_eq!(interrupted, Vec::new());
        assert_eq!(
            ports.history.find(finished.id()).await.unwrap(),
            Some(finished)
        );
    }

    #[tokio::test]
    async fn should_not_end_a_run_before_it_started_when_the_clock_is_behind() {
        let (ports, use_case) = fixture();
        let record = running_since(1, "2026-05-12T11:00:00Z");
        ports.history.save(&record).await.unwrap();

        use_case.mark_interrupted_runs().await.unwrap();

        let stored = ports.history.find(record.id()).await.unwrap().unwrap();
        assert_eq!(stored.finished_at(), Some(at("2026-05-12T11:00:00Z")));
    }
}
