//! Configuration commands, queries and the startup check.

use api::messages::{EntityKind, RejectionReason};
use api::views::OutcomeView;
use domain::ids::ExecutionRecordId;
use domain::run::execution_record::{ExecutionRecord, RunTrigger};
use uuid::Uuid;

use super::*;
use crate::ports::repository::Repository;
use crate::testing::places::folder_destination;

#[tokio::test]
async fn should_reject_invalid_input_without_announcing_a_change() {
    let mut fixture = Fixture::new();

    let result = fixture
        .command(Command::CreatePlan {
            plan: plan_choices("   ", &["/home/anna"]),
        })
        .await;

    assert_eq!(
        result,
        Err(CommandRejected {
            reason: RejectionReason::EmptyName
        })
    );
    assert_eq!(fixture.published_events(), Vec::new());
}

#[tokio::test]
async fn should_create_a_plan_with_its_folders_and_destinations_in_one_command() {
    let mut fixture = Fixture::new();

    let result = fixture
        .command(Command::CreatePlan {
            plan: plan_choices("Photos", &["/home/anna"]),
        })
        .await;

    let Ok(CommandAccepted::PlanCreated(plan_id)) = result else {
        panic!("plan not created: {result:?}");
    };
    assert_eq!(
        fixture.published_events(),
        vec![Event::ConfigurationChanged]
    );
    match fixture.query(Query::ListPlans).await {
        QueryResult::Plans(plans) => {
            assert_eq!(plans[0].id, plan_id);
            assert_eq!(plans[0].settings.source_folders, vec![path("/home/anna")]);
            assert_eq!(plans[0].settings.destinations.len(), 1);
        }
        other => panic!("unexpected answer {other:?}"),
    }
}

#[tokio::test]
async fn should_edit_a_plan_and_announce_the_change() {
    let mut fixture = Fixture::new();
    let Ok(CommandAccepted::PlanCreated(plan_id)) = fixture
        .command(Command::CreatePlan {
            plan: plan_choices("Photos", &["/home/anna/photos"]),
        })
        .await
    else {
        panic!("plan not created");
    };
    fixture.published_events();

    let result = fixture
        .command(Command::EditPlanChoices {
            id: plan_id,
            plan: plan_choices("Family photos", &["/home/anna/photos", "/home/anna/videos"]),
        })
        .await;

    assert_eq!(result, Ok(CommandAccepted::Done));
    assert_eq!(
        fixture.published_events(),
        vec![Event::ConfigurationChanged]
    );
    match fixture.query(Query::ListPlans).await {
        QueryResult::Plans(plans) => {
            assert_eq!(plans[0].settings.name, "Family photos");
            assert_eq!(
                plans[0].settings.source_folders,
                vec![path("/home/anna/photos"), path("/home/anna/videos")]
            );
        }
        other => panic!("unexpected answer {other:?}"),
    }
}

#[tokio::test]
async fn should_list_plans_sorted_by_name_regardless_of_case() {
    let fixture = Fixture::new();
    fixture.create_plan("Weekly").await;
    fixture.create_plan("daily").await;

    let names = match fixture.query(Query::ListPlans).await {
        QueryResult::Plans(plans) => plans
            .into_iter()
            .map(|plan| plan.settings.name)
            .collect::<Vec<_>>(),
        other => panic!("unexpected answer {other:?}"),
    };

    assert_eq!(names, vec!["daily".to_string(), "Weekly".to_string()]);
}

#[tokio::test]
async fn should_refuse_history_pages_without_entries() {
    let fixture = Fixture::new();
    let plan_id = fixture.create_plan("Daily").await;

    let answer = fixture
        .query(Query::GetHistory {
            plan_id,
            page_number: 0,
            page_size: 0,
        })
        .await;

    assert_eq!(
        answer,
        QueryResult::Failed {
            reason: RejectionReason::ZeroPageSize
        }
    );
}

#[tokio::test]
async fn should_refuse_to_edit_an_unknown_plan() {
    let fixture = Fixture::new();

    let result = fixture
        .command(Command::EditPlanChoices {
            id: BackupPlanId(Uuid::from_u128(u128::MAX)),
            plan: plan_choices("Daily", &["/home/anna"]),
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
async fn should_mark_runs_left_open_by_an_earlier_session_as_interrupted() {
    let ports = ports();
    let plan_id = domain::ids::BackupPlanId::from_uuid(Uuid::from_u128(300));
    let left_open = ExecutionRecord::start(
        ExecutionRecordId::from_uuid(Uuid::from_u128(50)),
        plan_id,
        folder_destination("/mnt/nas"),
        RunTrigger::Manual,
        at_second(0),
        None,
    );
    ports.history.save(&left_open).await.unwrap();

    let fixture = Fixture::on(ports);
    let history = fixture.history(BackupPlanId(plan_id.as_uuid())).await;

    assert_eq!(history.len(), 1);
    assert_eq!(history[0].outcome, Some(OutcomeView::Interrupted));
}

#[tokio::test]
async fn should_store_preferences_and_announce_them() {
    let mut fixture = Fixture::new();
    let german = api::views::PreferencesView {
        language: Some(api::views::LanguageView::German),
        ..Default::default()
    };
    assert_eq!(
        fixture.query(Query::GetPreferences).await,
        QueryResult::Preferences(api::views::PreferencesView::default())
    );

    let result = fixture
        .command(Command::SetPreferences {
            preferences: german.clone(),
        })
        .await;

    assert_eq!(result, Ok(CommandAccepted::Done));
    assert_eq!(
        fixture.query(Query::GetPreferences).await,
        QueryResult::Preferences(german.clone())
    );
    assert!(
        fixture
            .published_events()
            .contains(&Event::PreferencesChanged {
                preferences: german
            })
    );
}

#[tokio::test]
async fn should_let_the_system_start_lazymum_at_login_when_asked() {
    let fixture = Fixture::new();
    let preferences = api::views::PreferencesView {
        starts_with_computer: true,
        ..Default::default()
    };

    let result = fixture
        .command(Command::SetPreferences {
            preferences: preferences.clone(),
        })
        .await;

    assert_eq!(result, Ok(CommandAccepted::Done));
    assert_eq!(
        crate::ports::autostart::Autostart::is_enabled(&fixture.ports.autostart),
        Ok(true)
    );
    assert_eq!(
        fixture.query(Query::GetPreferences).await,
        QueryResult::Preferences(preferences)
    );
}

#[tokio::test]
async fn should_change_nothing_when_the_system_refuses_to_start_lazymum_at_login() {
    let fixture = Fixture::new();
    fixture.ports.autostart.fail_with("access denied");

    let result = fixture
        .command(Command::SetPreferences {
            preferences: api::views::PreferencesView {
                language: Some(api::views::LanguageView::German),
                starts_with_computer: true,
            },
        })
        .await;

    assert_eq!(
        result,
        Err(CommandRejected {
            reason: RejectionReason::AutostartFailed {
                message: "access denied".to_string()
            }
        })
    );
    assert_eq!(
        fixture.query(Query::GetPreferences).await,
        QueryResult::Preferences(api::views::PreferencesView::default()),
        "the language wasn't stored either, and the start with the computer reads as off"
    );
}

async fn places(fixture: &Fixture) -> Vec<api::views::BackupPlaceView> {
    match fixture.query(Query::ListBackupPlaces).await {
        QueryResult::BackupPlaces(places) => places,
        other => panic!("no places: {other:?}"),
    }
}

#[tokio::test]
async fn should_add_rename_move_and_delete_a_folder_place_and_announce_each_change() {
    let mut fixture = Fixture::new();

    let Ok(CommandAccepted::PlaceAdded(id)) = fixture
        .command(Command::AddFolderPlace {
            name: "NAS".to_string(),
            path: path("/mnt/nas"),
        })
        .await
    else {
        panic!("place not added");
    };
    let renamed = fixture
        .command(Command::RenamePlace {
            id,
            name: "Server".to_string(),
        })
        .await;
    let moved = fixture
        .command(Command::MoveFolderPlace {
            id,
            path: path("/mnt/server"),
        })
        .await;
    let after_changes = places(&fixture).await;
    let deleted = fixture.command(Command::DeletePlace { id }).await;

    assert_eq!(renamed, Ok(CommandAccepted::Done));
    assert_eq!(moved, Ok(CommandAccepted::Done));
    assert_eq!(deleted, Ok(CommandAccepted::Done));
    assert_eq!(
        after_changes,
        vec![api::views::BackupPlaceView {
            id,
            name: "Server".to_string(),
            kind: api::views::PlaceKindView::Folder {
                path: path("/mnt/server")
            },
        }]
    );
    assert_eq!(places(&fixture).await, Vec::new());
    assert_eq!(
        fixture.published_events(),
        vec![Event::ConfigurationChanged; 4]
    );
}

#[tokio::test]
async fn should_refuse_a_folder_saved_as_a_place_already() {
    let fixture = Fixture::new();
    fixture
        .command(Command::AddFolderPlace {
            name: "NAS".to_string(),
            path: path("/mnt/nas"),
        })
        .await
        .unwrap();

    let result = fixture
        .command(Command::AddFolderPlace {
            name: "Server".to_string(),
            path: path("/mnt/nas"),
        })
        .await;

    assert_eq!(
        result.map_err(|rejected| rejected.reason),
        Err(RejectionReason::FolderAlreadySaved {
            path: path("/mnt/nas")
        })
    );
}

#[tokio::test]
async fn should_show_the_backup_places_with_their_plans_and_free_space() {
    let fixture = Fixture::new();
    fixture
        .ports
        .file_system
        .add_directory(&absolute_path("/mnt/nas"));
    fixture.ports.file_system.set_free_space_in_bytes(5_000);
    fixture
        .command(Command::CreatePlan {
            plan: plan_choices("Photos", &["/home/anna/photos"]),
        })
        .await
        .unwrap();

    let answer = fixture.query(Query::GetBackupPlacesOverview).await;

    let QueryResult::BackupPlacesOverview(places) = answer else {
        panic!("no overview: {answer:?}");
    };
    assert_eq!(places.len(), 1);
    assert_eq!(places[0].place.name, "nas");
    assert_eq!(places[0].used_by, vec!["Photos".to_string()]);
    assert_eq!(places[0].location, Some(path("/mnt/nas")));
    assert_eq!(places[0].free_space_in_bytes, Some(5_000));
    assert!(places[0].capabilities.is_some());
}
