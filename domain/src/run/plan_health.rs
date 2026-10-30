//! How a plan is doing, judged from the newest record on each of its destinations.

use crate::run::execution_record::{ExecutionRecord, RunOutcome};

/// How a plan is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanHealth {
    /// No destination has a record yet.
    NotBackedUpYet,
    /// A destination's newest record has no outcome yet.
    Running,
    /// Every destination holds the current files.
    BackedUp,
    /// Some destinations hold the current files, or a run was partly successful, stopped or skipped.
    NeedsAttention {
        /// Destinations whose newest run backed up everything.
        backed_up_destinations: usize,
        /// Destinations with a record.
        destinations: usize,
    },
    /// The newest run failed on every destination.
    Failed,
}

impl PlanHealth {
    /// Judges the plan from the newest record of each destination that has one.
    ///
    /// It failed only when it failed everywhere. Backed up to some places but not others needs attention.
    pub fn of(latest_records: &[ExecutionRecord]) -> Self {
        let outcomes: Vec<Option<&RunOutcome>> = latest_records
            .iter()
            .map(ExecutionRecord::outcome)
            .collect();
        let backed_up_destinations = outcomes
            .iter()
            .filter(|outcome| outcome.is_some_and(RunOutcome::backs_up_everything))
            .count();
        if outcomes.is_empty() {
            Self::NotBackedUpYet
        } else if outcomes.contains(&None) {
            Self::Running
        } else if backed_up_destinations == outcomes.len() {
            Self::BackedUp
        } else if outcomes
            .iter()
            .all(|outcome| matches!(outcome, Some(RunOutcome::Failed(_))))
        {
            Self::Failed
        } else {
            Self::NeedsAttention {
                backed_up_destinations,
                destinations: outcomes.len(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use test_case::test_case;
    use uuid::Uuid;

    use super::*;
    use crate::ids::{BackupPlanId, ExecutionRecordId};
    use crate::run::execution_record::{FailureReason, RunStatistics, RunTrigger};
    use crate::test_support::{at_second, destination};

    fn record(place: u128, outcome: Option<RunOutcome>) -> ExecutionRecord {
        let mut record = ExecutionRecord::start(
            ExecutionRecordId::from_uuid(Uuid::from_u128(place)),
            BackupPlanId::from_uuid(Uuid::nil()),
            destination(place, None),
            RunTrigger::Manual,
            at_second(0),
            None,
        );
        if let Some(outcome) = outcome {
            record
                .finish(outcome, RunStatistics::default(), at_second(1))
                .unwrap();
        }
        record
    }

    fn failed() -> Option<RunOutcome> {
        Some(RunOutcome::Failed(FailureReason::DestinationUnreachable))
    }

    #[test_case(&[], PlanHealth::NotBackedUpYet ; "no record yet")]
    #[test_case(&[Some(RunOutcome::Success), None], PlanHealth::Running ; "one destination still running")]
    #[test_case(&[Some(RunOutcome::Success), Some(RunOutcome::NothingChanged)], PlanHealth::BackedUp ; "backed up everywhere")]
    #[test_case(&[failed(), failed()], PlanHealth::Failed ; "failed everywhere")]
    #[test_case(&[Some(RunOutcome::Success), failed()], PlanHealth::NeedsAttention { backed_up_destinations: 1, destinations: 2 } ; "failed on one destination")]
    #[test_case(&[Some(RunOutcome::Stopped)], PlanHealth::NeedsAttention { backed_up_destinations: 0, destinations: 1 } ; "stopped")]
    #[test_case(&[Some(RunOutcome::PartialFailure { failed_files: Vec::new() })], PlanHealth::NeedsAttention { backed_up_destinations: 0, destinations: 1 } ; "some files missing")]
    fn should_judge_a_plan_from_its_newest_records(
        outcomes: &[Option<RunOutcome>],
        expected: PlanHealth,
    ) {
        let records: Vec<ExecutionRecord> = outcomes
            .iter()
            .enumerate()
            .map(|(index, outcome)| record(index as u128 + 1, outcome.clone()))
            .collect();

        assert_eq!(PlanHealth::of(&records), expected);
    }
}
