//! Plans started by their schedule, missed runs caught up and slots skipped while running.

use std::sync::Mutex;

use api::views::{OutcomeView, SkipReasonView, TimeOfDayView, TriggerView};
use domain::configuration::destination_group::Destination;
use domain::configuration::schedule::Schedule;
use domain::ids::{BackupPlanId as DomainBackupPlanId, ExecutionRecordId};
use domain::run::execution_record::{ExecutionRecord, RunOutcome, RunStatistics, RunTrigger};
use jiff::SignedDuration;
use jiff::civil::time;
use uuid::Uuid;

use super::*;
use crate::ports::repository::Repository;
use crate::testing::stored_plan::StoredPlan;

/// The fixture starts at 10:00, so the next 08:00 is 22 hours away.
const UNTIL_TOMORROW_AT_EIGHT: SignedDuration = SignedDuration::from_hours(22);

fn daily_at_eight() -> Option<ScheduleView> {
    Some(ScheduleView::Daily {
        time_of_day: TimeOfDayView { hour: 8, minute: 0 },
    })
}

/// Stores a successful scheduled run, which the plan's schedule counts from.
async fn store_scheduled_run(ports: &InMemoryPorts, plan_id: BackupPlanId, started_at: &str) {
    let started_at: jiff::Zoned = started_at.parse().unwrap();
    let mut record = ExecutionRecord::start(
        ExecutionRecordId::from_uuid(Uuid::from_u128(started_at.timestamp().as_second() as u128)),
        DomainBackupPlanId::from_uuid(plan_id.0),
        Destination::LocalFolder {
            path: absolute_path("/mnt/nas"),
        },
        RunTrigger::Schedule,
        started_at.timestamp(),
        None,
    );
    record
        .finish(
            RunOutcome::Success,
            RunStatistics::default(),
            started_at.timestamp(),
        )
        .unwrap();
    ports.history.save(&record).await.unwrap();
}

/// Stores a plan running daily at 08:00 directly, as an earlier session left it.
async fn store_daily_plan(ports: &InMemoryPorts) -> BackupPlanId {
    let plan = StoredPlan::default()
        .scheduled(Some(Schedule::Daily {
            time_of_day: time(8, 0, 0, 0),
        }))
        .store(ports)
        .await;
    BackupPlanId(plan.id().as_uuid())
}

fn add_source_file(fixture: &Fixture) {
    fixture.ports.file_system.add_file(
        &absolute_path("/home/anna/notes.txt"),
        b"todo",
        at_second(0),
    );
}

#[tokio::test]
async fn should_start_a_plan_when_its_schedule_is_due() {
    let mut fixture = Fixture::new();
    add_source_file(&fixture);
    let plan_id = fixture
        .create_scheduled_plan("Daily", daily_at_eight())
        .await;
    store_scheduled_run(&fixture.ports, plan_id, "2026-05-12T08:00[Europe/Berlin]").await;
    fixture.published_events();

    fixture.ports.clock.advance(UNTIL_TOMORROW_AT_EIGHT);
    fixture.events_until_run_finished(plan_id).await;

    let history = fixture.history(plan_id).await;
    assert_eq!(history[0].trigger, TriggerView::Schedule);
    assert_eq!(history[0].outcome, Some(OutcomeView::Success));
}

#[tokio::test]
async fn should_catch_up_a_run_missed_while_the_app_was_closed() {
    let ports = ports();
    let plan_id = store_daily_plan(&ports).await;
    store_scheduled_run(&ports, plan_id, "2026-05-11T08:00[Europe/Berlin]").await;
    ports.file_system.add_file(
        &absolute_path("/home/anna/notes.txt"),
        b"todo",
        at_second(0),
    );

    let mut fixture = Fixture::on(ports);
    fixture.events_until_run_finished(plan_id).await;

    let history = fixture.history(plan_id).await;
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].trigger, TriggerView::Schedule);
    assert_eq!(history[0].outcome, Some(OutcomeView::Success));
}

#[tokio::test]
async fn should_not_start_a_plan_before_its_schedule_is_due() {
    let fixture = Fixture::new();
    let plan_id = fixture
        .create_scheduled_plan("Daily", daily_at_eight())
        .await;
    store_scheduled_run(&fixture.ports, plan_id, "2026-05-12T08:00[Europe/Berlin]").await;

    fixture
        .ports
        .clock
        .advance(UNTIL_TOMORROW_AT_EIGHT - SignedDuration::from_mins(1));
    tokio::time::sleep(Duration::from_millis(50)).await;

    assert_eq!(fixture.history(plan_id).await.len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn should_record_a_skipped_run_when_the_schedule_is_due_during_a_run() {
    let mut fixture = Fixture::new();
    add_source_file(&fixture);
    let plan_id = fixture
        .create_scheduled_plan("Daily", daily_at_eight())
        .await;
    store_scheduled_run(&fixture.ports, plan_id, "2026-05-12T08:00[Europe/Berlin]").await;
    let (copy_started, copying) = std::sync::mpsc::channel::<()>();
    let (release, released) = std::sync::mpsc::channel::<()>();
    let copy_started = Mutex::new(copy_started);
    let released = Mutex::new(released);
    fixture.ports.file_system.run_before_copy(move |_| {
        let _ = copy_started.lock().unwrap().send(());
        let _ = released.lock().unwrap().recv_timeout(PATIENCE);
    });
    fixture
        .command(Command::RunPlanNow { plan_id })
        .await
        .unwrap();
    tokio::task::spawn_blocking(move || copying.recv_timeout(PATIENCE))
        .await
        .unwrap()
        .expect("the manual run starts copying");
    fixture.published_events();

    fixture.ports.clock.advance(UNTIL_TOMORROW_AT_EIGHT);
    let skipped = loop {
        let event = tokio::time::timeout(PATIENCE, fixture.events.recv())
            .await
            .expect("the scheduled run is skipped")
            .unwrap();
        if let Event::RunSkipped { entry, .. } = event {
            break entry;
        }
    };
    release.send(()).unwrap();
    fixture.events_until_run_finished(plan_id).await;

    let history = fixture.history(plan_id).await;
    assert!(
        history
            .iter()
            .any(|entry| entry.trigger == TriggerView::Schedule
                && entry.outcome
                    == Some(OutcomeView::Skipped {
                        reason: SkipReasonView::AlreadyRunning
                    })),
        "{history:?}"
    );
    assert!(
        history.contains(&skipped),
        "the announced entry is the stored one"
    );
}

#[tokio::test]
async fn should_tell_when_each_plan_runs_next() {
    let fixture = Fixture::new();
    let scheduled = fixture
        .create_scheduled_plan("Daily", daily_at_eight())
        .await;
    let manual = fixture.create_plan("Manual").await;

    let QueryResult::Plans(plans) = fixture.query(Query::ListPlans).await else {
        panic!("no plans");
    };

    let next_run = |plan_id| {
        plans
            .iter()
            .find(|plan| plan.id == plan_id)
            .unwrap()
            .next_scheduled_run_at
    };
    let tomorrow_at_eight: jiff::Zoned = "2026-05-13T08:00[Europe/Berlin]".parse().unwrap();
    assert_eq!(next_run(scheduled), Some(tomorrow_at_eight.timestamp()));
    assert_eq!(next_run(manual), None);
}
