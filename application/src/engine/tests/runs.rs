//! Running, stopping and starting over plans in the engine.

use api::messages::{EntityKind, RejectionReason};
use api::views::{OutcomeView, PlanHealthView};
use uuid::Uuid;

use super::*;
use crate::engine::conversion::ToView;
use crate::ports::file_system::FileSystem;
use crate::testing::places::folder_destination_view;
use crate::testing::stored_plan::StoredPlan;

fn count(events: &[Event], matches: impl Fn(&Event) -> bool) -> usize {
    events.iter().filter(|event| matches(event)).count()
}

#[tokio::test]
async fn should_run_a_plan_and_report_its_progress() {
    let mut fixture = Fixture::new();
    fixture.ports.file_system.add_file(
        &absolute_path("/home/anna/notes.txt"),
        b"todo",
        at_second(0),
    );
    let plan_id = fixture.create_plan("Daily").await;
    fixture.published_events();

    let accepted = fixture
        .command(Command::RunPlanNow {
            plan_id,
            even_if_sync_waits: false,
        })
        .await;
    let events = fixture.events_until_run_finished(plan_id).await;

    assert_eq!(accepted, Ok(CommandAccepted::Done));
    assert!(matches!(
        events.first(),
        Some(Event::RunStarted {
            is_resumed: false,
            ..
        })
    ));
    assert!(
        count(&events, |event| matches!(
            event,
            Event::BackupProgress { .. }
        )) >= 1
    );
    assert!(events.iter().any(|event| matches!(
        event,
        Event::DestinationFinished { entry, .. } if entry.outcome == Some(OutcomeView::Success)
    )));
    let history = fixture.history(plan_id).await;
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].outcome, Some(OutcomeView::Success));
}

#[tokio::test]
async fn should_refuse_to_run_a_plan_that_is_already_running() {
    let mut fixture = Fixture::new();
    let plan_id = fixture.create_plan("Daily").await;
    fixture.published_events();

    let (first, second) = tokio::join!(
        fixture.engine.command(Command::RunPlanNow {
            plan_id,
            even_if_sync_waits: false,
        }),
        fixture.engine.command(Command::RunPlanNow {
            plan_id,
            even_if_sync_waits: false,
        }),
    );
    let events = fixture.events_until_run_finished(plan_id).await;

    assert_eq!(first, Ok(CommandAccepted::Done));
    assert_eq!(
        second,
        Err(CommandRejected {
            reason: RejectionReason::AlreadyRunning
        })
    );
    assert!(events.contains(&Event::RunRejected {
        plan_id,
        reason: RejectionReason::AlreadyRunning
    }));
}

#[tokio::test]
async fn should_let_a_plan_run_again_once_its_run_finished() {
    let mut fixture = Fixture::new();
    let plan_id = fixture.create_plan("Daily").await;
    fixture
        .command(Command::RunPlanNow {
            plan_id,
            even_if_sync_waits: false,
        })
        .await
        .unwrap();
    fixture.events_until_run_finished(plan_id).await;

    let again = fixture
        .command(Command::RunPlanNow {
            plan_id,
            even_if_sync_waits: false,
        })
        .await;

    assert_eq!(again, Ok(CommandAccepted::Done));
}

#[tokio::test]
async fn should_refuse_to_run_an_unknown_plan() {
    let fixture = Fixture::new();

    let result = fixture
        .command(Command::RunPlanNow {
            plan_id: BackupPlanId(Uuid::from_u128(999)),
            even_if_sync_waits: false,
        })
        .await;

    assert_eq!(
        result,
        Err(CommandRejected {
            reason: RejectionReason::NotFound {
                kind: EntityKind::Plan
            }
        })
    );
}

#[tokio::test]
async fn should_stop_a_running_plan() {
    let mut fixture = Fixture::new();
    fixture.ports.file_system.add_file(
        &absolute_path("/home/anna/notes.txt"),
        b"todo",
        at_second(0),
    );
    let plan_id = fixture.create_plan("Daily").await;

    let (run, stop) = tokio::join!(
        fixture.engine.command(Command::RunPlanNow {
            plan_id,
            even_if_sync_waits: false,
        }),
        fixture.engine.command(Command::StopRun { plan_id }),
    );
    fixture.events_until_run_finished(plan_id).await;

    assert_eq!(run, Ok(CommandAccepted::Done));
    assert_eq!(stop, Ok(CommandAccepted::Done));
    assert_eq!(
        fixture.history(plan_id).await,
        Vec::new(),
        "stopped before it started writing"
    );
}

#[tokio::test]
async fn should_refuse_to_stop_a_plan_that_is_not_running() {
    let fixture = Fixture::new();
    let plan_id = fixture.create_plan("Daily").await;

    let result = fixture.command(Command::StopRun { plan_id }).await;

    assert_eq!(
        result,
        Err(CommandRejected {
            reason: RejectionReason::NotRunning
        })
    );
}

#[tokio::test]
async fn should_report_progress_at_most_ten_times_a_second() {
    let mut fixture = Fixture::new();
    fixture.ports.file_system.add_file(
        &absolute_path("/home/anna/big.bin"),
        &[1; 100_000],
        at_second(0),
    );
    let plan_id = fixture.create_plan("Daily").await;
    fixture.published_events();

    fixture
        .command(Command::RunPlanNow {
            plan_id,
            even_if_sync_waits: false,
        })
        .await
        .unwrap();
    let events = fixture.events_until_run_finished(plan_id).await;

    // The clock doesn't move, so only the first update and the completing one get through.
    let progress: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::BackupProgress { progress, .. } => Some(progress),
            _ => None,
        })
        .collect();
    assert_eq!(progress.len(), 2, "{progress:?}");
    assert_eq!(progress[1].percent_complete, 100.0);
}

#[tokio::test]
async fn should_start_over_by_discarding_unfinished_snapshots() {
    let fixture = Fixture::new();
    let plan_id = fixture.create_plan("Daily").await;
    fixture.ports.file_system.add_plan_marker(
        &absolute_path("/mnt/nas/lazymum/Daily"),
        PlanMarker {
            plan_id: plan_id.into_domain(),
            plan_name: None,
            retention_policy: None,
        },
    );
    fixture
        .ports
        .file_system
        .add_directory(&absolute_path(&format!(
            "/mnt/nas/lazymum/Daily/2026-05-12T09-00-00+0200.partial-{}",
            test_computer_id()
        )));

    let result = fixture
        .command(Command::DiscardUnfinishedBackup { plan_id })
        .await;

    assert_eq!(result, Ok(CommandAccepted::Done));
    let remaining = fixture
        .ports
        .file_system
        .list_directory_names(&absolute_path("/mnt/nas/lazymum/Daily"))
        .await
        .unwrap();
    assert_eq!(remaining, vec![".lazymum-plan".to_string()]);
}

#[tokio::test]
async fn should_refuse_to_start_over_while_the_plan_runs() {
    let mut fixture = Fixture::new();
    let plan_id = fixture.create_plan("Daily").await;

    let (_, discard) = tokio::join!(
        fixture.engine.command(Command::RunPlanNow {
            plan_id,
            even_if_sync_waits: false,
        }),
        fixture
            .engine
            .command(Command::DiscardUnfinishedBackup { plan_id }),
    );
    fixture.events_until_run_finished(plan_id).await;

    assert_eq!(
        discard,
        Err(CommandRejected {
            reason: RejectionReason::AlreadyRunning
        })
    );
}

#[tokio::test]
async fn should_refuse_to_delete_a_plan_while_it_runs() {
    let mut fixture = Fixture::new();
    let plan_id = fixture.create_plan("Daily").await;

    let (_, delete) = tokio::join!(
        fixture.engine.command(Command::RunPlanNow {
            plan_id,
            even_if_sync_waits: false,
        }),
        fixture.engine.command(Command::DeletePlan { id: plan_id }),
    );
    fixture.events_until_run_finished(plan_id).await;

    assert_eq!(
        delete,
        Err(CommandRejected {
            reason: RejectionReason::AlreadyRunning
        })
    );
}

#[tokio::test]
async fn should_list_the_newest_snapshot_after_a_run() {
    let mut fixture = Fixture::new();
    fixture.ports.file_system.add_file(
        &absolute_path("/home/anna/notes.txt"),
        b"todo",
        at_second(0),
    );
    let plan_id = fixture.create_plan("Daily").await;
    fixture.published_events();
    fixture
        .command(Command::RunPlanNow {
            plan_id,
            even_if_sync_waits: false,
        })
        .await
        .unwrap();
    fixture.events_until_run_finished(plan_id).await;

    let answer = fixture.query(Query::ListNewestSnapshots { plan_id }).await;

    let QueryResult::NewestSnapshots(folders) = answer else {
        panic!("no backup folders: {answer:?}");
    };
    let plan_folder = absolute_path("/mnt/nas/lazymum/Daily").to_view();
    let snapshot_folder = folders[0].snapshot_folder.as_ref().unwrap();
    assert!(folders[0].is_reachable);
    assert_eq!(snapshot_folder.parent(), Some(plan_folder.as_path()));
}

#[tokio::test]
async fn should_refuse_to_list_the_newest_snapshots_of_an_unknown_plan() {
    let fixture = Fixture::new();

    let answer = fixture
        .query(Query::ListNewestSnapshots {
            plan_id: BackupPlanId(Uuid::from_u128(999)),
        })
        .await;

    assert_eq!(
        answer,
        QueryResult::Failed {
            reason: RejectionReason::NotFound {
                kind: EntityKind::Plan
            }
        }
    );
}

#[tokio::test]
async fn should_tell_the_latest_result_on_each_destination_of_a_plan() {
    let mut fixture = Fixture::new();
    fixture.ports.file_system.add_file(
        &absolute_path("/home/anna/notes.txt"),
        b"todo",
        at_second(0),
    );
    fixture
        .ports
        .file_system
        .add_directory(&absolute_path("/mnt/nas"));
    let plan_id = StoredPlan::default()
        .to(&["/mnt/nas", "/mnt/missing"])
        .store(&fixture.ports)
        .await
        .id()
        .to_view();

    fixture
        .command(Command::RunPlanNow {
            plan_id,
            even_if_sync_waits: false,
        })
        .await
        .unwrap();
    let events = fixture.events_until_run_finished(plan_id).await;
    let answer = fixture.query(Query::GetLatestEntries { plan_id }).await;

    let QueryResult::LatestEntries { entries, health } = answer else {
        panic!("no entries: {answer:?}");
    };
    let backed_up_to_one_of_two = PlanHealthView::NeedsAttention {
        backed_up_destinations: 1,
        destinations: 2,
    };
    assert_eq!(health, backed_up_to_one_of_two);
    let last_health = events.iter().rev().find_map(|event| match event {
        Event::DestinationFinished { health, .. } => Some(*health),
        _ => None,
    });
    assert_eq!(last_health, Some(backed_up_to_one_of_two));
    let outcomes: Vec<_> = entries
        .iter()
        .map(|entry| (entry.destination.clone(), entry.outcome.clone()))
        .collect();
    assert_eq!(
        outcomes,
        vec![
            (
                Some(folder_destination_view("/mnt/nas")),
                Some(OutcomeView::Success)
            ),
            (
                Some(folder_destination_view("/mnt/missing")),
                Some(OutcomeView::Failed {
                    reason: api::views::FailureView::DestinationUnreachable
                })
            ),
        ]
    );
}
