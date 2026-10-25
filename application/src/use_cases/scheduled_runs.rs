//! When plans with a schedule are next due, counted from their history.

use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::{Arc, Mutex};

use domain::ids::{BackupPlanId, ExecutionRecordId};
use domain::run::execution_record::{ExecutionRecord, RunTrigger, SkipReason};
use jiff::{Timestamp, Zoned};

use crate::ports::Ports;
use crate::ports::clock::Clock;
use crate::ports::history_repository::{HistoryRepository, Page};
use crate::ports::id_generator::IdGenerator;
use crate::ports::repository::{Repository, RepositoryError};

/// Records read at a time while looking for the run a schedule counts from.
const HISTORY_PAGE_SIZE: NonZeroU32 = NonZeroU32::new(50).unwrap();

/// A plan and when it is next due. A time that has passed means it is due now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuePlan {
    /// The plan.
    pub plan_id: BackupPlanId,
    /// When it is due.
    pub due_at: Zoned,
}

/// Finds out when scheduled plans have to run, including runs missed while the app was closed.
pub struct ScheduledRuns<P: Ports> {
    ports: Arc<P>,
    /// When each plan was first asked about, for plans without a run their schedule counts from.
    first_seen: Mutex<HashMap<BackupPlanId, Zoned>>,
}

impl<P: Ports> ScheduledRuns<P> {
    /// Creates the use case on top of the given ports.
    pub fn new(ports: Arc<P>) -> Self {
        Self {
            ports,
            first_seen: Mutex::new(HashMap::new()),
        }
    }

    /// When each enabled plan with a schedule is next due, soonest first.
    ///
    /// A plan without a run its schedule counts from counts from when it was first asked about.
    pub async fn due_plans(&self) -> Result<Vec<DuePlan>, RepositoryError> {
        let now = self.ports.clock().now();
        let time_zone = now.time_zone().clone();
        let mut due_plans = Vec::new();
        for plan in self.ports.plans().list().await? {
            if !plan.is_enabled() || plan.schedule().is_none() {
                continue;
            }
            let anchor = match self.latest_run_counting_for_schedule(plan.id()).await? {
                Some(started_at) => started_at.to_zoned(time_zone.clone()),
                None => self.first_seen(plan.id(), &now),
            };
            if let Some(due_at) = plan.next_scheduled_run_after(&anchor) {
                due_plans.push(DuePlan {
                    plan_id: plan.id(),
                    due_at,
                });
            }
        }
        due_plans.sort_by_key(|due_plan| due_plan.due_at.timestamp());
        Ok(due_plans)
    }

    /// Records that the plan's schedule was due while it was already running.
    pub async fn record_skipped_run(
        &self,
        plan_id: BackupPlanId,
    ) -> Result<ExecutionRecord, RepositoryError> {
        let skipped = ExecutionRecord::skipped(
            ExecutionRecordId::from_uuid(self.ports.id_generator().new_uuid()),
            plan_id,
            RunTrigger::Schedule,
            self.ports.clock().now().timestamp(),
            SkipReason::AlreadyRunning,
        );
        self.ports.history().save(&skipped).await?;
        Ok(skipped)
    }

    fn first_seen(&self, plan_id: BackupPlanId, now: &Zoned) -> Zoned {
        // A poisoned lock only means another caller panicked, the times in it are still valid.
        let mut first_seen = self
            .first_seen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        first_seen
            .entry(plan_id)
            .or_insert_with(|| now.clone())
            .clone()
    }

    async fn latest_run_counting_for_schedule(
        &self,
        plan_id: BackupPlanId,
    ) -> Result<Option<Timestamp>, RepositoryError> {
        for number in 0.. {
            let page = Page {
                number,
                size: HISTORY_PAGE_SIZE,
            };
            let records = self.ports.history().list_for_plan(plan_id, page).await?;
            if let Some(record) = records.iter().find(|record| record.counts_for_schedule()) {
                return Ok(Some(record.started_at()));
            }
            if records.len() < HISTORY_PAGE_SIZE.get() as usize {
                break;
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU8;

    use domain::configuration::backup_plan::BackupPlan;
    use domain::configuration::destination_group::Destination;
    use domain::configuration::retention_policy::RetentionPolicy;
    use domain::configuration::schedule::Schedule;
    use domain::ids::{DestinationGroupId, ExecutionRecordId, SourceGroupId};
    use domain::name::Name;
    use domain::run::execution_record::{
        ExecutionRecord, FailureReason, RunOutcome, RunStatistics, RunTrigger, SkipReason,
    };
    use jiff::civil::time;
    use test_case::test_case;
    use uuid::Uuid;

    use super::*;
    use crate::testing::in_memory_ports::InMemoryPorts;
    use crate::testing::paths::absolute_path;

    const NOW: &str = "2026-05-12T10:00[Europe/Berlin]";

    fn zoned(text: &str) -> Zoned {
        text.parse().unwrap()
    }

    fn plan_id(number: u128) -> BackupPlanId {
        BackupPlanId::from_uuid(Uuid::from_u128(number))
    }

    fn daily_at_eight() -> Schedule {
        Schedule::Daily {
            time_of_day: time(8, 0, 0, 0),
        }
    }

    fn every_six_hours() -> Schedule {
        Schedule::EveryNumberOfHours {
            hours: NonZeroU8::new(6).unwrap(),
        }
    }

    struct Fixture {
        ports: Arc<InMemoryPorts>,
        scheduled_runs: ScheduledRuns<InMemoryPorts>,
        next_record_id: std::cell::Cell<u128>,
    }

    impl Fixture {
        fn new() -> Self {
            let ports = Arc::new(InMemoryPorts::starting_at(zoned(NOW)));
            let scheduled_runs = ScheduledRuns::new(Arc::clone(&ports));
            Self {
                ports,
                scheduled_runs,
                next_record_id: std::cell::Cell::new(1),
            }
        }

        async fn store_plan(&self, number: u128, schedule: Option<Schedule>) -> BackupPlan {
            let plan = BackupPlan::new(
                plan_id(number),
                Name::new(&format!("Plan {number}")).unwrap(),
                SourceGroupId::from_uuid(Uuid::from_u128(100)),
                DestinationGroupId::from_uuid(Uuid::from_u128(200)),
                schedule,
                RetentionPolicy::new(NonZeroU8::new(3).unwrap()),
            );
            self.ports.plans.save(&plan).await.unwrap();
            plan
        }

        async fn store_run(&self, trigger: RunTrigger, started_at: &str, outcome: RunOutcome) {
            let id = self.next_record_id.get();
            self.next_record_id.set(id + 1);
            let started_at = zoned(started_at).timestamp();
            let mut record = ExecutionRecord::start(
                ExecutionRecordId::from_uuid(Uuid::from_u128(id)),
                plan_id(1),
                Destination::LocalFolder {
                    path: absolute_path("/mnt/nas"),
                },
                trigger,
                started_at,
                None,
            );
            record
                .finish(outcome, RunStatistics::default(), started_at)
                .unwrap();
            self.ports.history.save(&record).await.unwrap();
        }

        async fn due_plans(&self) -> Vec<(BackupPlanId, Zoned)> {
            self.scheduled_runs
                .due_plans()
                .await
                .unwrap()
                .into_iter()
                .map(|due_plan| (due_plan.plan_id, due_plan.due_at))
                .collect()
        }
    }

    fn unreachable() -> RunOutcome {
        RunOutcome::Failed(FailureReason::DestinationUnreachable)
    }

    #[tokio::test]
    async fn should_schedule_only_enabled_plans_with_a_schedule() {
        let fixture = Fixture::new();
        fixture.store_plan(1, Some(daily_at_eight())).await;
        fixture.store_plan(2, None).await;
        let mut disabled = fixture.store_plan(3, Some(daily_at_eight())).await;
        disabled.disable();
        fixture.ports.plans.save(&disabled).await.unwrap();

        let due_plans = fixture.due_plans().await;

        assert_eq!(
            due_plans,
            vec![(plan_id(1), zoned("2026-05-13T08:00[Europe/Berlin]"))]
        );
    }

    #[test_case(Some(RunTrigger::Schedule), "2026-05-12T08:00[Europe/Berlin]", RunOutcome::Success, "2026-05-13T08:00[Europe/Berlin]" ; "the next slot after todays run")]
    #[test_case(Some(RunTrigger::Schedule), "2026-05-11T08:00[Europe/Berlin]", RunOutcome::Success, "2026-05-12T08:00[Europe/Berlin]" ; "todays slot passed while the app was closed")]
    #[test_case(Some(RunTrigger::Schedule), "2026-05-05T08:00[Europe/Berlin]", RunOutcome::Success, "2026-05-06T08:00[Europe/Berlin]" ; "a missed week catches up once")]
    #[test_case(Some(RunTrigger::Schedule), "2026-05-12T08:00[Europe/Berlin]", unreachable(), "2026-05-13T08:00[Europe/Berlin]" ; "a failed scheduled attempt waits for the next slot")]
    #[test_case(Some(RunTrigger::Manual), "2026-05-12T07:55[Europe/Berlin]", RunOutcome::Success, "2026-05-12T08:00[Europe/Berlin]" ; "a manual backup before the slot keeps the slot")]
    #[test_case(None, "", RunOutcome::Success, "2026-05-13T08:00[Europe/Berlin]" ; "a plan without runs waits for its first slot")]
    #[tokio::test]
    async fn should_count_a_daily_plan_from_its_latest_run_that_counts(
        trigger: Option<RunTrigger>,
        started_at: &str,
        outcome: RunOutcome,
        expected: &str,
    ) {
        let fixture = Fixture::new();
        fixture.store_plan(1, Some(daily_at_eight())).await;
        if let Some(trigger) = trigger {
            fixture.store_run(trigger, started_at, outcome).await;
        }

        let due_plans = fixture.due_plans().await;

        assert_eq!(due_plans, vec![(plan_id(1), zoned(expected))]);
    }

    #[tokio::test]
    async fn should_keep_counting_a_plan_without_runs_from_when_it_was_first_seen() {
        let fixture = Fixture::new();
        fixture.store_plan(1, Some(every_six_hours())).await;
        fixture.due_plans().await;

        fixture
            .ports
            .clock
            .advance(jiff::SignedDuration::from_hours(2));
        let due_plans = fixture.due_plans().await;

        assert_eq!(
            due_plans,
            vec![(plan_id(1), zoned("2026-05-12T16:00[Europe/Berlin]"))]
        );
    }

    #[tokio::test]
    async fn should_restart_an_interval_after_a_manual_backup() {
        let fixture = Fixture::new();
        fixture.store_plan(1, Some(every_six_hours())).await;
        fixture
            .store_run(
                RunTrigger::Schedule,
                "2026-05-12T06:00[Europe/Berlin]",
                RunOutcome::Success,
            )
            .await;
        fixture
            .store_run(
                RunTrigger::Manual,
                "2026-05-12T09:00[Europe/Berlin]",
                RunOutcome::Success,
            )
            .await;

        let due_plans = fixture.due_plans().await;

        assert_eq!(
            due_plans,
            vec![(plan_id(1), zoned("2026-05-12T15:00[Europe/Berlin]"))]
        );
    }

    #[tokio::test]
    async fn should_ignore_manual_attempts_that_did_not_complete_a_backup() {
        let fixture = Fixture::new();
        fixture.store_plan(1, Some(every_six_hours())).await;
        fixture
            .store_run(
                RunTrigger::Schedule,
                "2026-05-12T06:00[Europe/Berlin]",
                RunOutcome::Success,
            )
            .await;
        fixture
            .store_run(
                RunTrigger::Manual,
                "2026-05-12T09:00[Europe/Berlin]",
                unreachable(),
            )
            .await;

        let due_plans = fixture.due_plans().await;

        assert_eq!(
            due_plans,
            vec![(plan_id(1), zoned("2026-05-12T12:00[Europe/Berlin]"))]
        );
    }

    #[tokio::test]
    async fn should_record_a_skipped_scheduled_run_at_the_current_time() {
        let fixture = Fixture::new();

        let skipped = fixture
            .scheduled_runs
            .record_skipped_run(plan_id(1))
            .await
            .unwrap();

        assert_eq!(skipped.trigger(), RunTrigger::Schedule);
        assert_eq!(skipped.started_at(), zoned(NOW).timestamp());
        assert_eq!(
            skipped.outcome(),
            Some(&RunOutcome::Skipped(SkipReason::AlreadyRunning))
        );
        assert_eq!(
            fixture.ports.history.find(skipped.id()).await.unwrap(),
            Some(skipped)
        );
    }

    #[tokio::test]
    async fn should_count_from_a_skipped_scheduled_run() {
        let fixture = Fixture::new();
        fixture.store_plan(1, Some(every_six_hours())).await;
        fixture
            .scheduled_runs
            .record_skipped_run(plan_id(1))
            .await
            .unwrap();

        let due_plans = fixture.due_plans().await;

        assert_eq!(
            due_plans,
            vec![(plan_id(1), zoned("2026-05-12T16:00[Europe/Berlin]"))]
        );
    }

    #[tokio::test]
    async fn should_look_beyond_the_first_page_of_history() {
        let fixture = Fixture::new();
        fixture.store_plan(1, Some(every_six_hours())).await;
        fixture
            .store_run(
                RunTrigger::Schedule,
                "2026-05-11T06:00[Europe/Berlin]",
                RunOutcome::Success,
            )
            .await;
        for minute in 0..HISTORY_PAGE_SIZE.get() + 1 {
            let started_at = format!("2026-05-12T09:{minute:02}[Europe/Berlin]");
            fixture
                .store_run(RunTrigger::Manual, &started_at, RunOutcome::Stopped)
                .await;
        }

        let due_plans = fixture.due_plans().await;

        assert_eq!(
            due_plans,
            vec![(plan_id(1), zoned("2026-05-11T12:00[Europe/Berlin]"))]
        );
    }

    #[tokio::test]
    async fn should_list_the_soonest_plan_first() {
        let fixture = Fixture::new();
        fixture.store_plan(1, Some(daily_at_eight())).await;
        fixture.store_plan(2, Some(every_six_hours())).await;

        let due_plans = fixture.due_plans().await;

        assert_eq!(
            due_plans,
            vec![
                (plan_id(2), zoned("2026-05-12T16:00[Europe/Berlin]")),
                (plan_id(1), zoned("2026-05-13T08:00[Europe/Berlin]")),
            ]
        );
    }
}
