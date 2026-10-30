//! Finding plans on a place, setting them up here and syncing them through the engine.

use api::views::{
    DestinationChoiceView, PlanAdoptionView, PlanOptionsView, SourceView, UsbTriggerModeView,
};
use uuid::Uuid;

use super::*;

const DESKTOP_SNAPSHOT: &str = "2026-05-12T09-30-00+0200";

fn adoption(plan_id: BackupPlanId) -> PlanAdoptionView {
    PlanAdoptionView {
        plan_id,
        name: "Photos".to_string(),
        sources: vec![SourceView {
            name: "anna".to_string(),
            folder: path("/home/anna"),
        }],
        destinations: vec![DestinationChoiceView::NewFolder {
            path: path("/mnt/nas"),
        }],
        options: PlanOptionsView {
            schedule: None,
            versions_to_keep: 3,
            usb_trigger_mode: UsbTriggerModeView::StartAtOnce,
        },
    }
}

fn desktop_plan_id() -> BackupPlanId {
    BackupPlanId(Uuid::from_u128(77))
}

#[tokio::test]
async fn should_list_the_plans_on_a_place_with_their_newest_backup() {
    let fixture = Fixture::new();
    add_desktop_backup(&fixture.ports, desktop_plan_id(), DESKTOP_SNAPSHOT);

    let answer = fixture
        .query(Query::ListPlansOnPlace {
            folder: path("/mnt/nas/lazymum"),
        })
        .await;

    let QueryResult::PlansOnPlace { folder, plans } = answer else {
        panic!("unexpected answer {answer:?}");
    };
    assert_eq!(
        folder,
        path("/mnt/nas"),
        "the place above the picked lazymum folder"
    );
    assert_eq!(plans.len(), 1);
    assert_eq!(plans[0].plan_id, desktop_plan_id());
    assert_eq!(plans[0].plan_name.as_deref(), Some("Photos"));
    let backup = plans[0].newest_backup.as_ref().unwrap();
    assert_eq!(backup.computer_name.as_deref(), Some("desktop"));
    assert_eq!(backup.source_names, ["anna"]);
}

#[tokio::test]
async fn should_set_up_a_plan_from_a_place_and_tell_that_a_sync_waits() {
    let mut fixture = Fixture::new();
    add_desktop_backup(&fixture.ports, desktop_plan_id(), DESKTOP_SNAPSHOT);

    let result = fixture
        .command(Command::AdoptPlan {
            adoption: adoption(desktop_plan_id()),
        })
        .await;

    assert_eq!(result, Ok(CommandAccepted::PlanCreated(desktop_plan_id())));
    assert_eq!(
        fixture.published_events(),
        vec![Event::ConfigurationChanged]
    );
    let QueryResult::Plans(plans) = fixture.query(Query::ListPlans).await else {
        panic!("no plans");
    };
    let waiting = plans[0].waiting_sync.as_ref().expect("a sync waits");
    assert_eq!(waiting.computer_name, "desktop");
}

#[tokio::test]
async fn should_sync_a_plan_in_the_background() {
    let mut fixture = Fixture::new();
    add_desktop_backup(&fixture.ports, desktop_plan_id(), DESKTOP_SNAPSHOT);
    fixture
        .command(Command::AdoptPlan {
            adoption: adoption(desktop_plan_id()),
        })
        .await
        .unwrap();
    fixture.published_events();

    let accepted = fixture
        .command(Command::SyncPlanNow {
            plan_id: desktop_plan_id(),
        })
        .await;
    let events = fixture.events_until_run_finished(desktop_plan_id()).await;

    assert_eq!(accepted, Ok(CommandAccepted::Done));
    assert!(events.iter().any(|event| matches!(
        event,
        Event::DestinationFinished { entry, .. } if entry.trigger == TriggerView::Sync
    )));
    assert_eq!(
        fixture
            .ports
            .file_system
            .file_contents(&absolute_path("/home/anna/notes.txt")),
        Some(b"desktop notes".to_vec())
    );
}

#[tokio::test]
async fn should_tell_when_there_is_nothing_to_sync() {
    let mut fixture = Fixture::new();
    let plan_id = fixture.create_plan("Daily").await;
    fixture.published_events();

    fixture
        .command(Command::SyncPlanNow { plan_id })
        .await
        .unwrap();
    let events = fixture.events_until_run_finished(plan_id).await;

    assert_eq!(
        events,
        vec![
            Event::AlreadyInSync { plan_id },
            Event::RunFinished { plan_id }
        ]
    );
}

#[tokio::test]
async fn should_refuse_backup_now_while_a_sync_waits() {
    let mut fixture = Fixture::new();
    let plan_id = fixture.create_plan("Photos").await;
    add_desktop_backup(&fixture.ports, plan_id, DESKTOP_SNAPSHOT);
    fixture.published_events();

    let result = fixture
        .command(Command::RunPlanNow {
            plan_id,
            even_if_sync_waits: false,
        })
        .await;

    let Err(CommandRejected {
        reason: RejectionReason::SyncWaiting { waiting_sync },
    }) = result
    else {
        panic!("not refused: {result:?}");
    };
    assert_eq!(waiting_sync.computer_name, "desktop");
    assert_eq!(fixture.published_events(), Vec::new(), "nothing started");
}

#[tokio::test]
async fn should_back_up_now_anyway_when_asked_to() {
    let mut fixture = Fixture::new();
    let plan_id = fixture.create_plan("Photos").await;
    add_desktop_backup(&fixture.ports, plan_id, DESKTOP_SNAPSHOT);

    let result = fixture
        .command(Command::RunPlanNow {
            plan_id,
            even_if_sync_waits: true,
        })
        .await;
    let events = fixture.events_until_run_finished(plan_id).await;

    assert_eq!(result, Ok(CommandAccepted::Done));
    assert!(events.iter().any(|event| matches!(
        event,
        Event::DestinationFinished { entry, .. } if entry.trigger == TriggerView::Manual
    )));
}
