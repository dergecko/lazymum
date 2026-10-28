//! Finding plans on a place, setting them up here and syncing them through the engine.

use api::views::{DestinationChoiceView, PlanAdoptionView, SourceView, UsbTriggerModeView};
use domain::computer::Computer;
use domain::configuration::sources::SourceName;
use domain::ids::ComputerId;
use domain::name::Name;
use domain::snapshot::plan_marker::PlanMarker;
use domain::snapshot::snapshot_info::SnapshotInfo;
use uuid::Uuid;

use super::*;
use crate::engine::conversion::IntoDomain;

const DESKTOP_SNAPSHOT: &str = "2026-05-12T09-30-00+0200";

/// Puts the desktop's backup of plan `plan_id` named "Photos" with `/home/anna/notes.txt` onto the NAS.
fn add_desktop_backup(ports: &InMemoryPorts, plan_id: BackupPlanId) {
    let plan_folder = "/mnt/nas/lazymum/Photos";
    let marker = PlanMarker {
        plan_id: plan_id.into_domain(),
        plan_name: Some(Name::new("Photos").unwrap()),
        retention_policy: None,
    };
    let info = SnapshotInfo {
        computer: Computer {
            id: ComputerId::from_uuid(Uuid::from_u128(901)),
            name: Name::new("desktop").unwrap(),
        },
        source_names: vec![SourceName::new("anna").unwrap()],
    };
    let files = [
        (
            format!("{plan_folder}/.lazymum-plan"),
            marker.to_file_contents(),
        ),
        (
            format!("{plan_folder}/{DESKTOP_SNAPSHOT}/.lazymum-snapshot"),
            info.to_file_contents(),
        ),
        (
            format!("{plan_folder}/{DESKTOP_SNAPSHOT}/anna/notes.txt"),
            "desktop notes".to_string(),
        ),
    ];
    for (path, contents) in files {
        ports
            .file_system
            .add_file(&absolute_path(&path), contents.as_bytes(), at_second(20));
    }
}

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
        schedule: None,
        versions_to_keep: 3,
        usb_trigger_mode: UsbTriggerModeView::StartAtOnce,
    }
}

fn desktop_plan_id() -> BackupPlanId {
    BackupPlanId(Uuid::from_u128(77))
}

#[tokio::test]
async fn should_list_the_plans_on_a_place_with_their_newest_backup() {
    let fixture = Fixture::new();
    add_desktop_backup(&fixture.ports, desktop_plan_id());

    let answer = fixture
        .query(Query::ListPlansOnPlace {
            folder: path("/mnt/nas"),
        })
        .await;

    let QueryResult::PlansOnPlace(plans) = answer else {
        panic!("unexpected answer {answer:?}");
    };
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
    add_desktop_backup(&fixture.ports, desktop_plan_id());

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
    add_desktop_backup(&fixture.ports, desktop_plan_id());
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
async fn should_tell_when_another_computer_backed_up_while_the_app_is_open() {
    let mut fixture = Fixture::new();
    let plan_id = fixture.create_plan("Photos").await;
    fixture.published_events();

    add_desktop_backup(&fixture.ports, plan_id);
    let events = advance_until(&mut fixture, |event| {
        matches!(event, Event::WaitingSyncChanged { .. })
    })
    .await;

    let Some(Event::WaitingSyncChanged {
        plan_id: changed_plan_id,
        waiting_sync: Some(waiting),
    }) = events.last()
    else {
        panic!("no waiting sync among {events:?}");
    };
    assert_eq!(*changed_plan_id, plan_id);
    assert_eq!(waiting.computer_name, "desktop");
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
