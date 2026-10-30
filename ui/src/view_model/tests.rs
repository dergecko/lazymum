use api::ids::ExecutionRecordId;
use std::path::Path;

use api::views::{
    BackupOnPlaceView, BackupPlaceOverviewView, ConnectedDriveView, DestinationView, LanguageView,
    OutcomeView, PlaceKindView, PlanHealthView, PlanOnPlaceView, PlanOptionsView, PlanSettingsView,
    PreferencesView, TriggerView, UsbTriggerModeView, WaitingSyncView,
};
use test_case::test_case;
use uuid::Uuid;

use super::*;
use crate::places::PlaceEditing;
use crate::places::PlacesScreen;
use crate::wizard::PlaceChoice;

fn plan_id(number: u128) -> BackupPlanId {
    BackupPlanId(Uuid::from_u128(number))
}

fn plan(number: u128, name: &str) -> PlanView {
    PlanView {
        id: plan_id(number),
        settings: PlanSettingsView {
            name: name.to_string(),
            source_folders: vec![PathBuf::from("/home/anna/Pictures")],
            destinations: vec![
                nas_destination(),
                DestinationView {
                    place_id: device_id(7),
                    subfolder: None,
                },
            ],
            options: PlanOptionsView {
                schedule: None,
                versions_to_keep: 3,
                usb_trigger_mode: UsbTriggerModeView::StartAtOnce,
            },
        },
        is_enabled: true,
        next_scheduled_run_at: None,
        waiting_sync: None,
    }
}

fn entry(
    plan_number: u128,
    outcome: OutcomeView,
    leaves_resumable_snapshot: bool,
) -> HistoryEntryView {
    let is_backed_up = matches!(outcome, OutcomeView::Success | OutcomeView::NothingChanged);
    HistoryEntryView {
        id: ExecutionRecordId(Uuid::from_u128(500)),
        plan_id: plan_id(plan_number),
        destination: Some(nas_destination()),
        trigger: TriggerView::Manual,
        started_at: "2026-05-12T08:00:00Z".parse().unwrap(),
        finished_at: Some("2026-05-12T08:01:00Z".parse().unwrap()),
        resumed_from: None,
        outcome: Some(outcome),
        is_backed_up,
        statistics: None,
        leaves_resumable_snapshot,
        is_unfinished_snapshot_discarded: false,
        replaced_local_files: Vec::new(),
    }
}

fn progress(files_completed: u64) -> ProgressView {
    ProgressView {
        files_completed,
        total_files: 10,
        bytes_copied: files_completed * 100,
        total_bytes: 1000,
        percent_complete: files_completed as f64 * 10.0,
        estimated_time_remaining_in_seconds: Some(42),
    }
}

/// The request id of the only outgoing query or command, panicking otherwise.
fn single_request(outgoing: &[Outgoing]) -> RequestId {
    match outgoing {
        [Outgoing::Query { request_id, .. } | Outgoing::Command { request_id, .. }] => *request_id,
        other => panic!("expected exactly one request, got {other:?}"),
    }
}

fn queries(outgoing: &[Outgoing]) -> Vec<Query> {
    outgoing
        .iter()
        .filter_map(|message| match message {
            Outgoing::Query { query, .. } => Some(query.clone()),
            Outgoing::Command { .. } => None,
        })
        .collect()
}

/// A view model showing the given plans, each with the given latest entry.
/// The request id of the query among `outgoing`, panicking if it isn't there.
fn request_for(outgoing: &[Outgoing], wanted: &Query) -> RequestId {
    outgoing
        .iter()
        .find_map(|message| match message {
            Outgoing::Query { request_id, query } if query == wanted => Some(*request_id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no {wanted:?} among {outgoing:?}"))
}

fn showing(plans: Vec<(PlanView, Option<HistoryEntryView>)>) -> ViewModel {
    showing_plans(
        plans
            .into_iter()
            .map(|(plan, latest_entry)| {
                (
                    plan,
                    latest_entry.into_iter().collect(),
                    PlanHealthView::default(),
                )
            })
            .collect(),
    )
}

/// A view model showing the given plans, each with its latest entries and the health the engine judged.
fn showing_plans(plans: Vec<(PlanView, Vec<HistoryEntryView>, PlanHealthView)>) -> ViewModel {
    let (mut view_model, outgoing) = ViewModel::start(None, LanguageView::English);
    let follow_ups = view_model.receive(Incoming::QueryAnswered {
        request_id: request_for(&outgoing, &Query::ListPlans),
        result: QueryResult::Plans(plans.iter().map(|(plan, ..)| plan.clone()).collect()),
    });
    for (message, (_, entries, health)) in follow_ups.iter().zip(plans) {
        view_model.receive(Incoming::QueryAnswered {
            request_id: single_request(std::slice::from_ref(message)),
            result: QueryResult::LatestEntries { entries, health },
        });
    }
    view_model
}

fn button(view_model: &ViewModel, number: u128) -> PlanButton {
    view_model
        .plans()
        .iter()
        .find(|card| card.plan.id == plan_id(number))
        .unwrap()
        .button()
}

fn event(view_model: &mut ViewModel, event: Event) {
    view_model.receive(Incoming::Event(Box::new(event)));
}

#[test]
fn should_ask_for_the_plans_and_the_preferences_when_starting() {
    let (_, outgoing) = ViewModel::start(None, LanguageView::English);

    assert_eq!(
        queries(&outgoing),
        vec![
            Query::ListPlans,
            Query::ListBackupPlaces,
            Query::GetPreferences
        ]
    );
}

#[test]
fn should_follow_the_stored_and_changed_preferences() {
    let (mut view_model, outgoing) = ViewModel::start(None, LanguageView::English);
    let german = PreferencesView {
        language: Some(LanguageView::German),
        ..Default::default()
    };

    view_model.receive(Incoming::QueryAnswered {
        request_id: request_for(&outgoing, &Query::GetPreferences),
        result: QueryResult::Preferences(german.clone()),
    });
    assert_eq!(view_model.preferences, german);

    event(
        &mut view_model,
        Event::PreferencesChanged {
            preferences: PreferencesView::default(),
        },
    );
    assert_eq!(view_model.preferences, PreferencesView::default());
}

#[test]
fn should_send_a_chosen_language_and_show_it_at_once() {
    let mut view_model = showing(Vec::new());

    let outgoing = view_model.choose_language(Some(LanguageView::German));

    let german = PreferencesView {
        language: Some(LanguageView::German),
        ..Default::default()
    };
    assert_eq!(view_model.preferences, german);
    assert!(matches!(
        outgoing.as_slice(),
        [Outgoing::Command { command: Command::SetPreferences { preferences }, .. }] if *preferences == german
    ));
}

#[test]
fn should_show_the_plans_and_ask_for_each_latest_history_entry() {
    let (mut view_model, outgoing) = ViewModel::start(None, LanguageView::English);

    let follow_ups = view_model.receive(Incoming::QueryAnswered {
        request_id: request_for(&outgoing, &Query::ListPlans),
        result: QueryResult::Plans(vec![plan(1, "Daily"), plan(2, "Weekly")]),
    });

    let names: Vec<_> = view_model
        .plans()
        .iter()
        .map(|card| card.plan.settings.name.as_str())
        .collect();
    assert_eq!(names, vec!["Daily", "Weekly"]);
    assert_eq!(
        queries(&follow_ups),
        vec![
            Query::GetLatestEntries {
                plan_id: plan_id(1)
            },
            Query::GetLatestEntries {
                plan_id: plan_id(2)
            },
        ]
    );
}

#[test]
fn should_offer_backup_now_for_an_idle_plan() {
    let view_model = showing(vec![(
        plan(1, "Daily"),
        Some(entry(1, OutcomeView::Success, false)),
    )]);

    assert_eq!(button(&view_model, 1), PlanButton::BackupNow);
}

#[test]
fn should_offer_resume_when_the_latest_run_left_an_unfinished_backup() {
    let view_model = showing(vec![(
        plan(1, "Daily"),
        Some(entry(1, OutcomeView::Stopped, true)),
    )]);

    assert_eq!(button(&view_model, 1), PlanButton::Resume);
}

#[test]
fn should_show_starting_as_soon_as_backup_now_is_pressed() {
    let mut view_model = showing(vec![(plan(1, "Daily"), None)]);

    let outgoing = view_model.press_plan_button(plan_id(1));

    assert!(matches!(
        outgoing.as_slice(),
        [Outgoing::Command { command: Command::RunPlanNow { plan_id: pressed, even_if_sync_waits: false }, .. }] if *pressed == plan_id(1)
    ));
    assert_eq!(button(&view_model, 1), PlanButton::Starting);
    assert!(!button(&view_model, 1).is_enabled());
}

#[test]
fn should_send_nothing_when_a_disabled_button_is_pressed_again() {
    let mut view_model = showing(vec![(plan(1, "Daily"), None)]);
    view_model.press_plan_button(plan_id(1));

    let second_press = view_model.press_plan_button(plan_id(1));

    assert_eq!(second_press, Vec::new());
}

#[test]
fn should_offer_stop_once_the_run_started_and_send_stop_when_pressed() {
    let mut view_model = showing(vec![(plan(1, "Daily"), None)]);
    view_model.press_plan_button(plan_id(1));
    event(
        &mut view_model,
        Event::RunStarted {
            plan_id: plan_id(1),
            destination: nas_destination(),
            is_resumed: false,
        },
    );

    let outgoing = view_model.press_plan_button(plan_id(1));

    assert!(matches!(
        outgoing.as_slice(),
        [Outgoing::Command {
            command: Command::StopRun { .. },
            ..
        }]
    ));
    assert_eq!(button(&view_model, 1), PlanButton::Stopping);
}

#[test]
fn should_show_a_run_started_by_a_schedule_or_drive_as_running() {
    let mut view_model = showing(vec![(plan(1, "Daily"), None)]);

    event(
        &mut view_model,
        Event::RunStarted {
            plan_id: plan_id(1),
            destination: nas_destination(),
            is_resumed: false,
        },
    );

    assert_eq!(button(&view_model, 1), PlanButton::Stop);
}

#[test]
fn should_show_progress_while_running_and_clear_it_afterwards() {
    let mut view_model = showing(vec![(plan(1, "Daily"), None)]);
    event(
        &mut view_model,
        Event::BackupProgress {
            plan_id: plan_id(1),
            destination: nas_destination(),
            progress: progress(4),
        },
    );
    assert_eq!(view_model.plans()[0].progress, Some(progress(4)));

    event(
        &mut view_model,
        Event::RunFinished {
            plan_id: plan_id(1),
        },
    );

    assert_eq!(view_model.plans()[0].progress, None);
    assert_eq!(button(&view_model, 1), PlanButton::BackupNow);
}

#[test]
fn should_offer_resume_after_the_run_was_stopped() {
    let mut view_model = showing(vec![(plan(1, "Daily"), None)]);
    event(
        &mut view_model,
        Event::DestinationFinished {
            plan_id: plan_id(1),
            entry: entry(1, OutcomeView::Stopped, true),
            health: PlanHealthView::NeedsAttention {
                backed_up_destinations: 0,
                destinations: 1,
            },
        },
    );

    event(
        &mut view_model,
        Event::RunFinished {
            plan_id: plan_id(1),
        },
    );

    assert_eq!(button(&view_model, 1), PlanButton::Resume);
}

#[test]
fn should_return_to_idle_and_show_why_when_starting_is_refused() {
    let mut view_model = showing(vec![(plan(1, "Daily"), None)]);
    let outgoing = view_model.press_plan_button(plan_id(1));

    view_model.receive(Incoming::CommandAnswered {
        request_id: single_request(&outgoing),
        result: Err(CommandRejected {
            reason: RejectionReason::StorageUnavailable {
                message: "locked".to_string(),
            },
        }),
    });

    assert_eq!(button(&view_model, 1), PlanButton::BackupNow);
    assert_eq!(
        view_model.rejection,
        Some(RejectionReason::StorageUnavailable {
            message: "locked".to_string()
        })
    );
}

#[test]
fn should_offer_backup_now_after_starting_over() {
    let mut view_model = showing(vec![(
        plan(1, "Daily"),
        Some(entry(1, OutcomeView::Stopped, true)),
    )]);
    let outgoing = view_model.start_over(plan_id(1));
    assert!(matches!(
        outgoing.as_slice(),
        [Outgoing::Command {
            command: Command::DiscardUnfinishedBackup { .. },
            ..
        }]
    ));

    let follow_ups = view_model.receive(Incoming::CommandAnswered {
        request_id: single_request(&outgoing),
        result: Ok(CommandAccepted::Done),
    });
    let started_over = HistoryEntryView {
        leaves_resumable_snapshot: false,
        is_unfinished_snapshot_discarded: true,
        ..entry(1, OutcomeView::Stopped, true)
    };
    view_model.receive(Incoming::QueryAnswered {
        request_id: single_request(&follow_ups),
        result: QueryResult::LatestEntries {
            entries: vec![started_over.clone()],
            health: PlanHealthView::default(),
        },
    });

    assert_eq!(button(&view_model, 1), PlanButton::BackupNow);
    assert_eq!(view_model.plans()[0].latest_entries, vec![started_over]);
}

#[test]
fn should_reload_the_plans_and_places_when_the_configuration_changes() {
    let mut view_model = showing(vec![(plan(1, "Daily"), None)]);

    let outgoing = view_model.receive(Incoming::Event(Box::new(Event::ConfigurationChanged)));

    assert_eq!(
        queries(&outgoing),
        vec![Query::ListPlans, Query::ListBackupPlaces]
    );
}

#[test]
fn should_reload_the_plans_after_a_run_for_their_next_scheduled_time() {
    let mut view_model = showing(vec![(plan(1, "Daily"), None)]);

    let outgoing = view_model.receive(Incoming::Event(Box::new(Event::RunFinished {
        plan_id: plan_id(1),
    })));

    assert_eq!(queries(&outgoing), vec![Query::ListPlans]);
}

#[test]
fn should_keep_a_running_plan_running_when_the_plans_are_reloaded() {
    let mut view_model = showing(vec![(plan(1, "Daily"), None)]);
    event(
        &mut view_model,
        Event::RunStarted {
            plan_id: plan_id(1),
            destination: nas_destination(),
            is_resumed: false,
        },
    );
    let outgoing = view_model.receive(Incoming::Event(Box::new(Event::ConfigurationChanged)));

    view_model.receive(Incoming::QueryAnswered {
        request_id: request_for(&outgoing, &Query::ListPlans),
        result: QueryResult::Plans(vec![plan(1, "Daily renamed")]),
    });

    assert_eq!(view_model.plans()[0].plan.settings.name, "Daily renamed");
    assert_eq!(button(&view_model, 1), PlanButton::Stop);
}

fn view_model_with_complete_wizard() -> ViewModel {
    let mut view_model = showing(Vec::new());
    view_model.open_wizard();
    let wizard = view_model.wizard.as_mut().unwrap();
    wizard.add_source_folder("/home/anna/Documents".into());
    wizard.add_destination("/mnt/nas".into());
    for _ in 0..4 {
        wizard.next();
    }
    view_model
}

#[test]
fn should_open_and_close_the_wizard() {
    let mut view_model = showing(Vec::new());

    view_model.open_wizard();
    let opened = view_model.wizard.is_some();
    view_model.close_wizard();

    assert!(opened);
    assert!(view_model.wizard.is_none());
}

#[test]
fn should_send_the_new_plan_and_wait_for_the_engine() {
    let mut view_model = view_model_with_complete_wizard();

    let outgoing = view_model.create_plan();

    assert!(matches!(
        outgoing.as_slice(),
        [Outgoing::Command { command: Command::CreatePlan { plan: new_plan }, .. }]
            if new_plan.name == "Documents"
    ));
    assert!(view_model.wizard.as_ref().unwrap().is_creating);
}

#[test]
fn should_send_nothing_while_the_wizard_is_incomplete() {
    let mut view_model = showing(Vec::new());
    view_model.open_wizard();

    assert_eq!(view_model.create_plan(), Vec::new());
}

#[test]
fn should_close_the_wizard_once_the_plan_is_created() {
    let mut view_model = view_model_with_complete_wizard();
    let outgoing = view_model.create_plan();

    view_model.receive(Incoming::CommandAnswered {
        request_id: single_request(&outgoing),
        result: Ok(CommandAccepted::PlanCreated(plan_id(1))),
    });

    assert!(view_model.wizard.is_none());
}

#[test]
fn should_show_a_refused_plan_on_the_wizard_step_it_concerns() {
    let mut view_model = view_model_with_complete_wizard();
    let outgoing = view_model.create_plan();

    view_model.receive(Incoming::CommandAnswered {
        request_id: single_request(&outgoing),
        result: Err(CommandRejected {
            reason: RejectionReason::NestedSourceFolder {
                outer: "/home".into(),
                inner: "/home/anna/Documents".into(),
            },
        }),
    });

    let wizard = view_model.wizard.as_ref().unwrap();
    assert_eq!(wizard.step, crate::wizard::WizardStep::SourceFolders);
    assert!(wizard.rejection.is_some());
    assert!(
        view_model.rejection.is_none(),
        "shown in the wizard, not on the plan list"
    );
}

fn run(id: u128, plan_number: u128) -> HistoryEntryView {
    HistoryEntryView {
        id: ExecutionRecordId(Uuid::from_u128(id)),
        ..entry(plan_number, OutcomeView::Success, false)
    }
}

fn runs(ids: std::ops::Range<u128>, plan_number: u128) -> Vec<HistoryEntryView> {
    ids.map(|id| run(id, plan_number)).collect()
}

fn shown_run_ids(view_model: &ViewModel) -> Vec<u128> {
    view_model
        .history
        .as_ref()
        .unwrap()
        .entries()
        .iter()
        .map(|entry| entry.id.0.as_u128())
        .collect()
}

fn answer_history(
    view_model: &mut ViewModel,
    outgoing: &[Outgoing],
    entries: Vec<HistoryEntryView>,
) {
    view_model.receive(Incoming::QueryAnswered {
        request_id: single_request(outgoing),
        result: QueryResult::History(entries),
    });
}

#[test]
fn should_ask_for_the_newest_page_when_opening_the_history() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);

    let outgoing = view_model.open_history(plan_id(1));

    assert_eq!(view_model.history.as_ref().unwrap().plan_name, "Photos");
    assert_eq!(
        queries(&outgoing),
        vec![Query::GetHistory {
            plan_id: plan_id(1),
            page_number: 0,
            page_size: HISTORY_PAGE_SIZE,
        }]
    );
}

#[test]
fn should_show_the_runs_of_the_first_page() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);
    let outgoing = view_model.open_history(plan_id(1));

    answer_history(&mut view_model, &outgoing, runs(10..13, 1));

    assert_eq!(shown_run_ids(&view_model), vec![10, 11, 12]);
}

#[test_case(19, false ; "a short page is the last one")]
#[test_case(20, true ; "a full page may have older runs behind it")]
fn should_offer_older_runs_only_after_a_full_page(page_length: u128, is_offered: bool) {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);
    let outgoing = view_model.open_history(plan_id(1));

    answer_history(&mut view_model, &outgoing, runs(0..page_length, 1));

    let history = view_model.history.as_ref().unwrap();
    assert_eq!(history.can_load_older_runs(), is_offered);
}

#[test]
fn should_send_nothing_when_asking_for_older_runs_while_a_page_is_on_its_way() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);
    view_model.open_history(plan_id(1));

    assert!(view_model.load_older_runs().is_empty());
}

#[test]
fn should_append_older_runs_without_repeating_runs_already_shown() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);
    let outgoing = view_model.open_history(plan_id(1));
    answer_history(&mut view_model, &outgoing, runs(0..20, 1));

    let outgoing = view_model.load_older_runs();
    assert_eq!(
        queries(&outgoing),
        vec![Query::GetHistory {
            plan_id: plan_id(1),
            page_number: 1,
            page_size: HISTORY_PAGE_SIZE,
        }]
    );
    answer_history(&mut view_model, &outgoing, runs(19..22, 1));

    assert_eq!(shown_run_ids(&view_model), (0..22).collect::<Vec<_>>());
}

#[test]
fn should_put_a_run_that_just_finished_at_the_top_of_the_history() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);
    let outgoing = view_model.open_history(plan_id(1));
    answer_history(&mut view_model, &outgoing, runs(10..12, 1));

    event(
        &mut view_model,
        Event::DestinationFinished {
            plan_id: plan_id(1),
            entry: run(9, 1),
            health: PlanHealthView::BackedUp,
        },
    );

    assert_eq!(shown_run_ids(&view_model), vec![9, 10, 11]);
}

#[test]
fn should_replace_a_running_entry_once_it_finished() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);
    let outgoing = view_model.open_history(plan_id(1));
    let running = HistoryEntryView {
        outcome: None,
        finished_at: None,
        ..run(10, 1)
    };
    answer_history(&mut view_model, &outgoing, vec![running]);

    event(
        &mut view_model,
        Event::DestinationFinished {
            plan_id: plan_id(1),
            entry: run(10, 1),
            health: PlanHealthView::BackedUp,
        },
    );

    let history = view_model.history.as_ref().unwrap();
    assert_eq!(history.entries(), [run(10, 1)]);
}

#[test]
fn should_ignore_runs_of_other_plans() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None), (plan(2, "Music"), None)]);
    let first_outgoing = view_model.open_history(plan_id(1));
    view_model.close_history();
    let outgoing = view_model.open_history(plan_id(2));
    answer_history(&mut view_model, &outgoing, runs(20..21, 2));

    answer_history(&mut view_model, &first_outgoing, runs(10..11, 1));
    event(
        &mut view_model,
        Event::DestinationFinished {
            plan_id: plan_id(1),
            entry: run(11, 1),
            health: PlanHealthView::BackedUp,
        },
    );

    assert_eq!(shown_run_ids(&view_model), vec![20]);
}

#[test]
fn should_allow_asking_again_after_a_page_failed_to_load() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);
    let outgoing = view_model.open_history(plan_id(1));

    view_model.receive(Incoming::QueryAnswered {
        request_id: single_request(&outgoing),
        result: QueryResult::Failed {
            reason: RejectionReason::EngineStopped,
        },
    });

    assert_eq!(view_model.rejection, Some(RejectionReason::EngineStopped));
    assert_eq!(view_model.load_older_runs().len(), 1);
}

#[test]
fn should_close_the_history() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);
    view_model.open_history(plan_id(1));

    view_model.close_history();

    assert_eq!(view_model.history, None);
}

fn newest_snapshot(
    destination: &str,
    is_reachable: bool,
    snapshot_folder: Option<&str>,
) -> NewestSnapshotView {
    NewestSnapshotView {
        destination: DestinationView {
            place_id: device_id(8),
            subfolder: Some(destination.to_string()),
        },
        is_reachable,
        snapshot_folder: snapshot_folder.map(Into::into),
    }
}

fn answer_newest_snapshots(view_model: &mut ViewModel, folders: Vec<NewestSnapshotView>) {
    let outgoing = view_model.open_backup_folder(plan_id(1));
    view_model.receive(Incoming::QueryAnswered {
        request_id: single_request(&outgoing),
        result: QueryResult::NewestSnapshots(folders),
    });
}

fn listed_newest_snapshots(view_model: &ViewModel) -> Option<Vec<NewestSnapshotView>> {
    view_model.plans()[0].newest_snapshots.clone()
}

#[test]
fn should_ask_where_the_backups_are_when_opening_the_backup_folder() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);

    let outgoing = view_model.open_backup_folder(plan_id(1));

    assert_eq!(
        queries(&outgoing),
        vec![Query::ListNewestSnapshots {
            plan_id: plan_id(1)
        }]
    );
}

#[test]
fn should_open_the_only_backup_folder_directly() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);

    answer_newest_snapshots(
        &mut view_model,
        vec![newest_snapshot(
            "/mnt/nas",
            true,
            Some("/mnt/nas/lazymum/1/latest"),
        )],
    );

    assert_eq!(
        view_model.take_folder_to_open(),
        Some("/mnt/nas/lazymum/1/latest".into())
    );
    assert_eq!(view_model.take_folder_to_open(), None);
    assert_eq!(listed_newest_snapshots(&view_model), None);
}

#[test_case(vec![newest_snapshot("/mnt/nas", true, Some("/mnt/nas/a")), newest_snapshot("/mnt/usb", true, Some("/mnt/usb/b"))] ; "several destinations")]
#[test_case(vec![newest_snapshot("/mnt/nas", false, None)] ; "the only destination is not available")]
#[test_case(vec![newest_snapshot("/mnt/nas", true, None)] ; "no finished backup yet")]
fn should_list_the_backup_folders_when_there_is_no_single_one_to_open(
    folders: Vec<NewestSnapshotView>,
) {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);

    answer_newest_snapshots(&mut view_model, folders.clone());

    assert_eq!(view_model.take_folder_to_open(), None);
    assert_eq!(listed_newest_snapshots(&view_model), Some(folders));
}

#[test]
fn should_close_the_list_of_backup_folders() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);
    answer_newest_snapshots(
        &mut view_model,
        vec![newest_snapshot("/mnt/nas", false, None)],
    );

    view_model.close_backup_folders(plan_id(1));

    assert_eq!(listed_newest_snapshots(&view_model), None);
}

fn device_id(number: u128) -> BackupPlaceId {
    BackupPlaceId(Uuid::from_u128(number))
}

fn ready_event(plan_number: u128, device_number: u128) -> Event {
    Event::PlanReady {
        plan_id: plan_id(plan_number),
        device_id: device_id(device_number),
        drive_label: "Blue stick".to_string(),
    }
}

fn ready_drive(view_model: &ViewModel) -> Option<ReadyDrive> {
    view_model.plans()[0].ready_drive.clone()
}

#[test]
fn should_show_a_plan_ready_while_its_drive_is_plugged_in() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);

    event(&mut view_model, ready_event(1, 7));
    assert_eq!(
        ready_drive(&view_model),
        Some(ReadyDrive {
            device_id: device_id(7),
            label: "Blue stick".to_string()
        })
    );

    event(
        &mut view_model,
        Event::DriveDisconnected {
            device_id: device_id(7),
        },
    );
    assert_eq!(ready_drive(&view_model), None);
}

#[test]
fn should_keep_a_plan_ready_when_another_drive_is_unplugged() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);
    event(&mut view_model, ready_event(1, 7));

    event(
        &mut view_model,
        Event::DriveDisconnected {
            device_id: device_id(8),
        },
    );

    assert!(ready_drive(&view_model).is_some());
}

#[test]
fn should_stop_showing_a_plan_ready_once_it_runs() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);
    event(&mut view_model, ready_event(1, 7));

    event(
        &mut view_model,
        Event::RunStarted {
            plan_id: plan_id(1),
            destination: DestinationView {
                place_id: device_id(7),
                subfolder: None,
            },
            is_resumed: false,
        },
    );

    assert_eq!(ready_drive(&view_model), None);
}

fn stick(registered: Option<&str>) -> ConnectedDriveView {
    ConnectedDriveView {
        mount_path: "/media/stick".into(),
        volume_label: "STICK".to_string(),
        registered: registered.map(|name| BackupPlaceView {
            id: device_id(7),
            name: name.to_string(),
            kind: PlaceKindView::UsbDrive,
        }),
        capabilities: None,
    }
}

/// A view model with the places screen open, showing `drives` plugged in and the NAS as the only place.
fn showing_drives(drives: Vec<ConnectedDriveView>) -> ViewModel {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);
    let outgoing = view_model.open_places_screen();
    view_model.receive(Incoming::QueryAnswered {
        request_id: request_for(&outgoing, &Query::ListConnectedDrives),
        result: QueryResult::ConnectedDrives(drives),
    });
    view_model.receive(Incoming::QueryAnswered {
        request_id: request_for(&outgoing, &Query::GetBackupPlacesOverview),
        result: QueryResult::BackupPlacesOverview(vec![nas_overview()]),
    });
    view_model
}

fn nas_overview() -> BackupPlaceOverviewView {
    BackupPlaceOverviewView {
        place: nas(),
        used_by: vec!["Photos".to_string()],
        location: Some("/mnt/nas".into()),
        free_space_in_bytes: Some(5_000_000_000),
        capabilities: None,
    }
}

/// The only command among `outgoing`, panicking otherwise.
fn single_command(outgoing: &[Outgoing]) -> Command {
    match outgoing {
        [Outgoing::Command { command, .. }] => command.clone(),
        other => panic!("expected exactly one command, got {other:?}"),
    }
}

fn places_screen(view_model: &mut ViewModel) -> &mut PlacesScreen {
    view_model.places_screen.as_mut().unwrap()
}

#[test]
fn should_ask_for_the_places_and_the_connected_drives_when_opening_the_places_screen() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);

    let outgoing = view_model.open_places_screen();

    assert_eq!(
        queries(&outgoing),
        vec![Query::GetBackupPlacesOverview, Query::ListConnectedDrives]
    );
    assert!(view_model.places_screen.as_ref().unwrap().is_loading());
}

#[test]
fn should_show_the_places_with_their_plans() {
    let view_model = showing_drives(Vec::new());

    let screen = view_model.places_screen.as_ref().unwrap();
    assert_eq!(screen.overview(), [nas_overview()]);
    assert!(!screen.is_loading());
}

#[test]
fn should_offer_only_drives_that_are_not_used_for_backups_yet_as_new() {
    let mut registered = stick(Some("Blue stick"));
    registered.mount_path = "/media/blue".into();
    let view_model = showing_drives(vec![registered, stick(None)]);

    let screen = view_model.places_screen.as_ref().unwrap();
    assert_eq!(screen.new_drives(), vec![stick(None)]);
}

#[test]
fn should_add_a_picked_folder_as_a_place_named_after_it() {
    let mut view_model = showing_drives(Vec::new());

    view_model.start_adding_folder_place("/mnt/backups".into());
    let suggested = places_screen(&mut view_model).editing.clone();
    let outgoing = view_model.save_place_edit();

    assert_eq!(
        suggested,
        Some(PlaceEditing::AddFolder {
            path: "/mnt/backups".into(),
            name: "backups".to_string(),
        })
    );
    assert_eq!(
        single_command(&outgoing),
        Command::AddFolderPlace {
            name: "backups".to_string(),
            path: "/mnt/backups".into(),
        }
    );
    assert!(view_model.save_place_edit().is_empty(), "sent only once");
    view_model.receive(Incoming::CommandAnswered {
        request_id: single_request(&outgoing),
        result: Ok(CommandAccepted::PlaceAdded(device_id(9))),
    });
    assert_eq!(places_screen(&mut view_model).editing, None);
}

#[test]
fn should_rename_a_place_starting_from_its_name() {
    let mut view_model = showing_drives(Vec::new());

    view_model.start_renaming_place(nas().id);
    let suggested = places_screen(&mut view_model).editing.clone();
    places_screen(&mut view_model).editing = Some(PlaceEditing::Rename {
        id: nas().id,
        name: "Server".to_string(),
    });
    let outgoing = view_model.save_place_edit();

    assert_eq!(
        suggested,
        Some(PlaceEditing::Rename {
            id: nas().id,
            name: "NAS".to_string(),
        })
    );
    assert_eq!(
        single_command(&outgoing),
        Command::RenamePlace {
            id: nas().id,
            name: "Server".to_string(),
        }
    );
}

#[test]
fn should_send_nothing_for_a_place_without_a_name() {
    let mut view_model = showing_drives(Vec::new());
    view_model.start_renaming_place(nas().id);
    places_screen(&mut view_model).editing = Some(PlaceEditing::Rename {
        id: nas().id,
        name: "  ".to_string(),
    });

    assert!(view_model.save_place_edit().is_empty());
}

#[test]
fn should_move_and_delete_a_place() {
    let mut view_model = showing_drives(Vec::new());

    let moved = view_model.move_folder_place(nas().id, "/mnt/server".into());
    view_model.receive(Incoming::CommandAnswered {
        request_id: single_request(&moved),
        result: Ok(CommandAccepted::Done),
    });
    let deleted = view_model.delete_place(nas().id);

    assert_eq!(
        single_command(&moved),
        Command::MoveFolderPlace {
            id: nas().id,
            path: "/mnt/server".into(),
        }
    );
    assert_eq!(
        single_command(&deleted),
        Command::DeletePlace { id: nas().id }
    );
}

#[test]
fn should_show_why_a_change_of_a_place_was_refused() {
    let mut view_model = showing_drives(Vec::new());
    view_model.start_adding_folder_place("/mnt/nas".into());
    let outgoing = view_model.save_place_edit();

    view_model.receive(Incoming::CommandAnswered {
        request_id: single_request(&outgoing),
        result: Err(CommandRejected {
            reason: RejectionReason::FolderAlreadySaved {
                path: "/mnt/nas".into(),
            },
        }),
    });

    let screen = places_screen(&mut view_model);
    assert!(!screen.is_saving);
    assert!(screen.editing.is_some(), "the name field stays open");
    assert_eq!(
        screen.rejection,
        Some(RejectionReason::FolderAlreadySaved {
            path: "/mnt/nas".into()
        })
    );
    assert!(view_model.rejection.is_none(), "shown on the places screen");
}

#[test]
fn should_reload_the_places_while_the_places_screen_is_open() {
    let mut view_model = showing_drives(Vec::new());

    let outgoing = view_model.receive(Incoming::Event(Box::new(Event::ConfigurationChanged)));

    assert!(queries(&outgoing).contains(&Query::GetBackupPlacesOverview));
}

#[test]
fn should_show_the_connected_drives() {
    let view_model = showing_drives(vec![stick(None)]);

    let screen = view_model.places_screen.as_ref().unwrap();
    assert_eq!(screen.connected(), [stick(None)]);
    assert!(!screen.is_loading());
}

#[test_case(None, "STICK" ; "the volume name for a new drive")]
#[test_case(Some("Blue stick"), "Blue stick" ; "the given name for a registered drive")]
fn should_suggest_a_name_when_naming_a_drive(registered: Option<&str>, expected: &str) {
    let mut view_model = showing_drives(vec![stick(registered)]);

    places_screen(&mut view_model).start_naming("/media/stick".into());

    let naming = places_screen(&mut view_model).naming.clone().unwrap();
    assert_eq!(naming.label, expected);
}

#[test]
fn should_register_the_named_drive_and_close_the_name_field() {
    let mut view_model = showing_drives(vec![stick(None)]);
    places_screen(&mut view_model).start_naming("/media/stick".into());
    places_screen(&mut view_model)
        .naming
        .as_mut()
        .unwrap()
        .label = "Blue stick".to_string();

    let outgoing = view_model.register_drive();
    assert!(matches!(
        outgoing.as_slice(),
        [Outgoing::Command { command: Command::RegisterUsbDrive { mount_path, label }, .. }]
            if mount_path.as_path() == std::path::Path::new("/media/stick") && label == "Blue stick"
    ));
    view_model.receive(Incoming::CommandAnswered {
        request_id: single_request(&outgoing),
        result: Ok(CommandAccepted::UsbDriveRegistered(device_id(7))),
    });

    let screen = places_screen(&mut view_model);
    assert_eq!(screen.naming, None);
    assert!(!screen.is_registering);
}

#[test]
fn should_send_nothing_for_a_drive_without_a_name() {
    let mut view_model = showing_drives(vec![stick(None)]);
    places_screen(&mut view_model).start_naming("/media/stick".into());
    places_screen(&mut view_model)
        .naming
        .as_mut()
        .unwrap()
        .label = "  ".to_string();

    assert!(view_model.register_drive().is_empty());
}

#[test]
fn should_show_why_a_drive_was_not_registered() {
    let mut view_model = showing_drives(vec![stick(None)]);
    places_screen(&mut view_model).start_naming("/media/stick".into());
    let outgoing = view_model.register_drive();

    view_model.receive(Incoming::CommandAnswered {
        request_id: single_request(&outgoing),
        result: Err(CommandRejected {
            reason: RejectionReason::NameTaken {
                name: "STICK".to_string(),
            },
        }),
    });

    let screen = places_screen(&mut view_model);
    assert!(
        screen.naming.is_some(),
        "the name can be changed and sent again"
    );
    assert_eq!(
        screen.rejection,
        Some(RejectionReason::NameTaken {
            name: "STICK".to_string()
        })
    );
}

#[test_case(Event::DrivesChanged ; "a drive plugged in or out")]
#[test_case(Event::ConfigurationChanged ; "a drive registered")]
fn should_reload_the_connected_drives_while_the_drives_screen_is_open(change: Event) {
    let mut view_model = showing_drives(vec![stick(None)]);

    let outgoing = view_model.receive(Incoming::Event(Box::new(change)));

    assert!(queries(&outgoing).contains(&Query::ListConnectedDrives));
}

#[test]
fn should_not_ask_for_drives_while_the_drives_screen_is_closed() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);

    let outgoing = view_model.receive(Incoming::Event(Box::new(Event::DrivesChanged)));

    assert!(outgoing.is_empty());
}

#[test]
fn should_offer_the_backup_places_in_the_wizard() {
    let mut view_model = showing(Vec::new());

    let outgoing = view_model.open_wizard();
    assert_eq!(queries(&outgoing), vec![Query::ListBackupPlaces]);
    view_model.receive(Incoming::QueryAnswered {
        request_id: single_request(&outgoing),
        result: QueryResult::BackupPlaces(vec![blue_stick(), nas()]),
    });

    assert_eq!(
        view_model.wizard.as_ref().unwrap().available_places,
        vec![blue_stick(), nas()]
    );
    assert_eq!(view_model.places(), [blue_stick(), nas()]);
}

#[test]
fn should_show_the_texts_in_the_chosen_language() {
    let mut view_model = showing(Vec::new());

    view_model.choose_language(Some(LanguageView::German));

    assert_eq!(view_model.localization.language(), LanguageView::German);
    assert_eq!(
        view_model.localization.text("plan-backup-now"),
        "Jetzt sichern"
    );
}

fn started_with(
    forced_language: Option<LanguageView>,
    system_language: LanguageView,
    stored: Option<LanguageView>,
) -> ViewModel {
    let (mut view_model, outgoing) = ViewModel::start(forced_language, system_language);
    view_model.receive(Incoming::QueryAnswered {
        request_id: request_for(&outgoing, &Query::GetPreferences),
        result: QueryResult::Preferences(PreferencesView {
            language: stored,
            ..Default::default()
        }),
    });
    view_model
}

#[test_case(None, LanguageView::German, None, LanguageView::German ; "the computer's language without a choice")]
#[test_case(None, LanguageView::German, Some(LanguageView::English), LanguageView::English ; "the stored choice over the computer's language")]
#[test_case(Some(LanguageView::German), LanguageView::English, Some(LanguageView::English), LanguageView::German ; "the command line over the stored choice")]
fn should_show_texts_in_the_language_that_wins(
    forced_language: Option<LanguageView>,
    system_language: LanguageView,
    stored: Option<LanguageView>,
    expected: LanguageView,
) {
    let view_model = started_with(forced_language, system_language, stored);

    assert_eq!(view_model.localization.language(), expected);
}

#[test]
fn should_let_a_click_on_the_flag_win_over_the_command_line() {
    let mut view_model = started_with(Some(LanguageView::German), LanguageView::German, None);

    view_model.choose_language(Some(LanguageView::English));

    assert_eq!(view_model.localization.language(), LanguageView::English);
}

#[test]
fn should_send_the_start_with_the_computer_together_with_the_chosen_language() {
    let mut view_model = showing(Vec::new());
    view_model.choose_language(Some(LanguageView::German));

    let outgoing = view_model.set_starts_with_computer(true);

    let expected = PreferencesView {
        language: Some(LanguageView::German),
        starts_with_computer: true,
    };
    assert_eq!(view_model.preferences, expected);
    assert!(matches!(
        outgoing.as_slice(),
        [Outgoing::Command { command: Command::SetPreferences { preferences }, .. }] if *preferences == expected
    ));
}

#[test]
fn should_put_the_settings_back_when_the_system_refuses() {
    let mut view_model = showing(Vec::new());
    let outgoing = view_model.set_starts_with_computer(true);

    view_model.receive(Incoming::CommandAnswered {
        request_id: single_request(&outgoing),
        result: Err(CommandRejected {
            reason: RejectionReason::AutostartFailed {
                message: "access denied".to_string(),
            },
        }),
    });

    assert!(!view_model.preferences.starts_with_computer);
    assert_eq!(
        view_model.rejection,
        Some(RejectionReason::AutostartFailed {
            message: "access denied".to_string()
        })
    );
}

#[test]
fn should_put_a_skipped_run_at_the_top_of_the_open_history() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);
    let outgoing = view_model.open_history(plan_id(1));
    answer_history(&mut view_model, &outgoing, runs(10..11, 1));
    let skipped = HistoryEntryView {
        outcome: Some(OutcomeView::Skipped {
            reason: api::views::SkipReasonView::AlreadyRunning,
        }),
        ..run(9, 1)
    };

    event(
        &mut view_model,
        Event::RunSkipped {
            plan_id: plan_id(1),
            entry: skipped,
        },
    );

    assert_eq!(shown_run_ids(&view_model), vec![9, 10]);
    assert_eq!(
        view_model.plans()[0].latest_entries,
        Vec::new(),
        "a skipped run has no destination to show on the card"
    );
}

fn failed() -> OutcomeView {
    OutcomeView::Failed {
        reason: api::views::FailureView::DeviceRemoved,
    }
}

/// The plan's entry on the place `place` that ended with `outcome`.
fn entry_on(place: u128, outcome: OutcomeView) -> HistoryEntryView {
    HistoryEntryView {
        id: ExecutionRecordId(Uuid::from_u128(600 + place)),
        destination: Some(DestinationView {
            place_id: device_id(place),
            subfolder: None,
        }),
        ..entry(1, outcome, false)
    }
}

/// A view model showing the plan "Photos" with the given latest entry on each of its destinations.
fn showing_entries(entries: Vec<HistoryEntryView>) -> ViewModel {
    showing_plans(vec![(
        plan(1, "Photos"),
        entries,
        PlanHealthView::default(),
    )])
}

fn needs_attention() -> PlanHealthView {
    PlanHealthView::NeedsAttention {
        backed_up_destinations: 1,
        destinations: 2,
    }
}

#[test_case(PlanHealthView::NotBackedUpYet, RunState::Idle, PlanStatus::NotBackedUpYet ; "never backed up")]
#[test_case(PlanHealthView::BackedUp, RunState::Running, PlanStatus::Running ; "running whatever came before")]
#[test_case(PlanHealthView::Running, RunState::Idle, PlanStatus::Running ; "still running on a destination")]
#[test_case(PlanHealthView::BackedUp, RunState::Idle, PlanStatus::BackedUp ; "backed up")]
#[test_case(needs_attention(), RunState::Idle, PlanStatus::NeedsAttention ; "needs attention")]
#[test_case(PlanHealthView::Failed, RunState::Idle, PlanStatus::Failed ; "failed")]
fn should_show_how_the_engine_judged_a_plan_unless_it_runs(
    health: PlanHealthView,
    run_state: RunState,
    expected: PlanStatus,
) {
    let mut view_model = showing_plans(vec![(plan(1, "Photos"), Vec::new(), health)]);
    if run_state == RunState::Running {
        event(
            &mut view_model,
            Event::RunStarted {
                plan_id: plan_id(1),
                destination: nas_destination(),
                is_resumed: false,
            },
        );
    }

    assert_eq!(view_model.plans()[0].status(), expected);
}

#[test_case(Section::Plans ; "the plans")]
#[test_case(Section::BackupPlaces ; "the drives")]
#[test_case(Section::Settings ; "the settings")]
fn should_show_only_the_chosen_section(section: Section) {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);
    view_model.open_wizard();
    view_model.open_history(plan_id(1));
    view_model.open_places_screen();
    view_model.open_editor(plan_id(1));
    view_model.is_settings_open = true;

    view_model.show_section(section);

    assert_eq!(view_model.section(), section);
    assert!(view_model.wizard.is_none());
    assert!(view_model.history.is_none());
    assert!(view_model.editor.is_none());
}

#[test]
fn should_ask_for_the_places_and_drives_when_showing_the_backup_places() {
    let mut view_model = showing(Vec::new());

    let outgoing = view_model.show_section(Section::BackupPlaces);

    assert_eq!(
        queries(&outgoing),
        vec![Query::GetBackupPlacesOverview, Query::ListConnectedDrives]
    );
}

#[test]
fn should_count_the_wizard_and_the_history_as_part_of_the_plans() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);
    view_model.open_places_screen();

    view_model.open_wizard();

    assert_eq!(view_model.section(), Section::Plans);
}

#[test_case(Vec::new(), None ; "no plans")]
#[test_case(vec![PlanHealthView::BackedUp, PlanHealthView::BackedUp], Some(PlanStatus::BackedUp) ; "all backed up")]
#[test_case(vec![PlanHealthView::BackedUp, PlanHealthView::NotBackedUpYet], Some(PlanStatus::NotBackedUpYet) ; "one not backed up yet")]
#[test_case(vec![PlanHealthView::BackedUp, needs_attention(), PlanHealthView::Failed], Some(PlanStatus::Failed) ; "the worst of all")]
fn should_sum_up_how_all_plans_are_doing(
    healths: Vec<PlanHealthView>,
    expected: Option<PlanStatus>,
) {
    let plans = healths
        .into_iter()
        .enumerate()
        .map(|(index, health)| {
            let number = index as u128 + 1;
            (plan(number, &format!("Plan {number}")), Vec::new(), health)
        })
        .collect();
    let view_model = showing_plans(plans);

    assert_eq!(view_model.overall_status(), expected);
}

fn blue_stick() -> BackupPlaceView {
    BackupPlaceView {
        id: device_id(7),
        name: "Blue stick".to_string(),
        kind: PlaceKindView::UsbDrive,
    }
}

fn nas() -> BackupPlaceView {
    BackupPlaceView {
        id: device_id(8),
        name: "NAS".to_string(),
        kind: PlaceKindView::Folder {
            path: "/mnt/nas".into(),
        },
    }
}

fn nas_destination() -> DestinationView {
    DestinationView {
        place_id: device_id(8),
        subfolder: None,
    }
}

/// Answers the editor's question for the backup places of `plan()`, the NAS and the blue stick.
fn answer_editor(view_model: &mut ViewModel, outgoing: &[Outgoing]) {
    view_model.receive(Incoming::QueryAnswered {
        request_id: request_for(outgoing, &Query::ListBackupPlaces),
        result: QueryResult::BackupPlaces(vec![blue_stick(), nas()]),
    });
}

fn view_model_editing_photos() -> ViewModel {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);
    let outgoing = view_model.open_editor(plan_id(1));
    answer_editor(&mut view_model, &outgoing);
    view_model
}

#[test]
fn should_ask_for_the_backup_places_when_opening_the_editor() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);

    let outgoing = view_model.open_editor(plan_id(1));

    assert_eq!(queries(&outgoing), vec![Query::ListBackupPlaces]);
    let editor = view_model.editor.as_ref().unwrap();
    assert_eq!(editor.plan_name, "Photos");
    assert!(editor.form.is_none(), "the form waits for the answers");
    assert_eq!(view_model.section(), Section::Plans);
}

#[test]
fn should_fill_the_editor_with_the_plan_once_everything_arrived() {
    let view_model = view_model_editing_photos();

    let form = view_model.editor.as_ref().unwrap().form.as_ref().unwrap();
    assert_eq!(form.name(&view_model.localization), "Photos");
    assert_eq!(
        form.source_folders,
        vec![PathBuf::from("/home/anna/Pictures")]
    );
    assert_eq!(
        form.chosen_places
            .iter()
            .map(|chosen| chosen.place.clone())
            .collect::<Vec<_>>(),
        vec![PlaceChoice::Saved(nas()), PlaceChoice::Saved(blue_stick())]
    );
}

#[test]
fn should_not_open_the_editor_while_the_plan_runs() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);
    view_model.press_plan_button(plan_id(1));

    let outgoing = view_model.open_editor(plan_id(1));

    assert!(outgoing.is_empty());
    assert!(view_model.editor.is_none());
}

#[test]
fn should_send_the_edited_plan_and_close_the_editor_once_accepted() {
    let mut view_model = view_model_editing_photos();
    let form = view_model.editor.as_mut().unwrap().form.as_mut().unwrap();
    form.add_source_folder("/home/anna/Videos".into());

    let outgoing = view_model.save_edit();

    match outgoing.as_slice() {
        [
            Outgoing::Command {
                command: Command::EditPlanChoices { id, plan },
                ..
            },
        ] => {
            assert_eq!(*id, plan_id(1));
            assert_eq!(
                plan.source_folders,
                vec![
                    PathBuf::from("/home/anna/Pictures"),
                    PathBuf::from("/home/anna/Videos")
                ]
            );
        }
        other => panic!("expected the edited plan, got {other:?}"),
    }
    assert!(view_model.editor.as_ref().unwrap().is_saving);
    assert!(view_model.save_edit().is_empty(), "sent only once");

    view_model.receive(Incoming::CommandAnswered {
        request_id: single_request(&outgoing),
        result: Ok(CommandAccepted::Done),
    });

    assert!(view_model.editor.is_none());
}

#[test]
fn should_show_why_an_edit_was_refused_in_the_editor() {
    let mut view_model = view_model_editing_photos();
    let outgoing = view_model.save_edit();

    view_model.receive(Incoming::CommandAnswered {
        request_id: single_request(&outgoing),
        result: Err(CommandRejected {
            reason: RejectionReason::NameTaken {
                name: "Photos".to_string(),
            },
        }),
    });

    let editor = view_model.editor.as_ref().unwrap();
    assert!(!editor.is_saving);
    assert_eq!(
        editor.form.as_ref().unwrap().rejection,
        Some(RejectionReason::NameTaken {
            name: "Photos".to_string()
        })
    );
    assert!(view_model.rejection.is_none(), "shown in the editor");
}

#[test]
fn should_send_delete_plan_and_close_the_editor_once_accepted() {
    let mut view_model = view_model_editing_photos();

    let outgoing = view_model.delete_plan(plan_id(1));

    assert_eq!(
        single_command(&outgoing),
        Command::DeletePlan { id: plan_id(1) }
    );
    assert!(view_model.editor.as_ref().unwrap().is_deleting);
    assert!(
        view_model.delete_plan(plan_id(1)).is_empty(),
        "sent only once"
    );
    assert!(
        view_model.save_edit().is_empty(),
        "no saving while deleting"
    );

    view_model.receive(Incoming::CommandAnswered {
        request_id: single_request(&outgoing),
        result: Ok(CommandAccepted::Done),
    });

    assert!(view_model.editor.is_none());
}

#[test]
fn should_show_why_deleting_a_plan_was_refused_in_the_editor() {
    let mut view_model = view_model_editing_photos();
    view_model.editor.as_mut().unwrap().is_confirming_deletion = true;
    let outgoing = view_model.delete_plan(plan_id(1));

    view_model.receive(Incoming::CommandAnswered {
        request_id: single_request(&outgoing),
        result: Err(CommandRejected {
            reason: RejectionReason::AlreadyRunning,
        }),
    });

    let editor = view_model.editor.as_ref().unwrap();
    assert!(!editor.is_deleting);
    assert!(!editor.is_confirming_deletion);
    assert_eq!(
        editor.form.as_ref().unwrap().rejection,
        Some(RejectionReason::AlreadyRunning)
    );
    assert!(view_model.rejection.is_none(), "shown in the editor");
}

#[test]
fn should_not_delete_a_plan_whose_editor_is_not_open() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None), (plan(3, "Music"), None)]);
    assert!(view_model.delete_plan(plan_id(1)).is_empty());

    let mut view_model = view_model_editing_photos();
    assert!(view_model.delete_plan(plan_id(3)).is_empty());
}

#[test]
fn should_replace_only_the_entry_of_the_destination_that_finished() {
    let mut view_model = showing_entries(vec![
        entry_on(1, OutcomeView::Success),
        entry_on(2, failed()),
    ]);

    event(
        &mut view_model,
        Event::DestinationFinished {
            plan_id: plan_id(1),
            entry: entry_on(2, OutcomeView::Success),
            health: PlanHealthView::BackedUp,
        },
    );

    assert_eq!(
        view_model.plans()[0].latest_entries,
        vec![
            entry_on(1, OutcomeView::Success),
            entry_on(2, OutcomeView::Success)
        ]
    );
    assert_eq!(view_model.plans()[0].status(), PlanStatus::BackedUp);
}

fn plan_with_waiting_sync() -> PlanView {
    PlanView {
        waiting_sync: Some(WaitingSyncView {
            computer_name: "desktop".to_string(),
            backed_up_at: "2026-05-12T08:00:00Z".parse().unwrap(),
        }),
        ..plan(1, "Photos")
    }
}

#[test]
fn should_offer_a_sync_once_another_computer_backed_up() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);

    event(
        &mut view_model,
        Event::WaitingSyncChanged {
            plan_id: plan_id(1),
            waiting_sync: plan_with_waiting_sync().waiting_sync,
        },
    );

    assert_eq!(
        view_model.plans()[0].plan.waiting_sync,
        plan_with_waiting_sync().waiting_sync
    );
}

#[test]
fn should_stop_offering_a_sync_that_is_not_waiting_anymore() {
    let mut view_model = showing(vec![(plan_with_waiting_sync(), None)]);

    event(
        &mut view_model,
        Event::WaitingSyncChanged {
            plan_id: plan_id(1),
            waiting_sync: None,
        },
    );

    assert_eq!(view_model.plans()[0].plan.waiting_sync, None);
}

#[test]
fn should_ask_to_sync_first_when_backing_up_while_another_computers_backup_waits() {
    let mut view_model = showing(vec![(plan_with_waiting_sync(), None)]);

    let outgoing = view_model.press_plan_button(plan_id(1));

    assert!(outgoing.is_empty());
    assert!(view_model.plans()[0].is_asking_to_sync_first);
    assert_eq!(view_model.plans()[0].run_state, RunState::Idle);
}

#[test]
fn should_sync_when_asked_and_show_it_as_starting() {
    let mut view_model = showing(vec![(plan_with_waiting_sync(), None)]);
    view_model.press_plan_button(plan_id(1));

    let outgoing = view_model.sync_plan(plan_id(1));

    assert!(matches!(
        outgoing.as_slice(),
        [Outgoing::Command { command: Command::SyncPlanNow { plan_id: synced }, .. }] if *synced == plan_id(1)
    ));
    assert!(!view_model.plans()[0].is_asking_to_sync_first);
    assert_eq!(view_model.plans()[0].run_state, RunState::Starting);
}

#[test]
fn should_back_up_anyway_when_the_user_says_so() {
    let mut view_model = showing(vec![(plan_with_waiting_sync(), None)]);
    view_model.press_plan_button(plan_id(1));

    let outgoing = view_model.back_up_anyway(plan_id(1));

    assert!(matches!(
        outgoing.as_slice(),
        [Outgoing::Command {
            command: Command::RunPlanNow {
                even_if_sync_waits: true,
                ..
            },
            ..
        }]
    ));
}

/// A sync of plan 1 that replaced `notes.txt`, changed on both computers.
fn sync_replacing_notes() -> Event {
    Event::DestinationFinished {
        plan_id: plan_id(1),
        entry: HistoryEntryView {
            trigger: TriggerView::Sync,
            replaced_local_files: vec!["anna/notes.txt".to_string()],
            ..entry(1, OutcomeView::Success, false)
        },
        health: PlanHealthView::BackedUp,
    }
}

#[test]
fn should_keep_telling_which_files_a_sync_replaced_after_the_backup_that_follows() {
    let mut view_model = showing(vec![(plan_with_waiting_sync(), None)]);
    view_model.sync_plan(plan_id(1));

    event(&mut view_model, sync_replacing_notes());
    event(
        &mut view_model,
        Event::DestinationFinished {
            plan_id: plan_id(1),
            entry: entry(1, OutcomeView::Success, false),
            health: PlanHealthView::BackedUp,
        },
    );

    assert_eq!(view_model.plans()[0].replaced_by_sync, ["anna/notes.txt"]);
}

#[test]
fn should_stop_telling_which_files_a_sync_replaced_once_dismissed() {
    let mut view_model = showing(vec![(plan_with_waiting_sync(), None)]);
    event(&mut view_model, sync_replacing_notes());

    view_model.dismiss_replaced_files(plan_id(1));

    assert!(view_model.plans()[0].replaced_by_sync.is_empty());
}

#[test]
fn should_ask_to_sync_first_when_the_engine_finds_a_waiting_sync() {
    let mut view_model = showing(vec![(plan(1, "Photos"), None)]);
    let outgoing = view_model.press_plan_button(plan_id(1));

    view_model.receive(Incoming::CommandAnswered {
        request_id: single_request(&outgoing),
        result: Err(CommandRejected {
            reason: RejectionReason::SyncWaiting {
                waiting_sync: plan_with_waiting_sync().waiting_sync.unwrap(),
            },
        }),
    });

    let card = &view_model.plans()[0];
    assert!(card.is_asking_to_sync_first);
    assert_eq!(card.run_state, RunState::Idle);
    assert_eq!(
        card.plan.waiting_sync,
        plan_with_waiting_sync().waiting_sync
    );
    assert_eq!(view_model.rejection, None, "the question is enough");
}

#[test]
fn should_neither_sync_nor_back_up_when_the_question_is_cancelled() {
    let mut view_model = showing(vec![(plan_with_waiting_sync(), None)]);
    view_model.press_plan_button(plan_id(1));

    view_model.cancel_sync_question(plan_id(1));

    assert!(!view_model.plans()[0].is_asking_to_sync_first);
}

fn plan_on_nas() -> PlanOnPlaceView {
    PlanOnPlaceView {
        plan_id: plan_id(77),
        plan_name: Some("Photos".to_string()),
        versions_to_keep: Some(3),
        newest_backup: Some(BackupOnPlaceView {
            backed_up_at: "2026-05-12T08:00:00Z".parse().unwrap(),
            computer_name: Some("desktop".to_string()),
            source_names: vec!["photos".to_string()],
        }),
        is_set_up_here: false,
    }
}

fn plugged_in_stick(registered: Option<BackupPlaceView>) -> ConnectedDriveView {
    ConnectedDriveView {
        mount_path: PathBuf::from("/media/anna/STICK"),
        volume_label: "STICK".to_string(),
        registered,
        capabilities: None,
    }
}

/// A view model with the adoption screen open and the stick plugged in.
fn adopting(registered: Option<BackupPlaceView>) -> ViewModel {
    let mut view_model = showing(Vec::new());
    let outgoing = view_model.open_adoption();
    view_model.receive(Incoming::QueryAnswered {
        request_id: request_for(&outgoing, &Query::ListConnectedDrives),
        result: QueryResult::ConnectedDrives(vec![plugged_in_stick(registered)]),
    });
    view_model
}

#[test]
fn should_look_for_plans_in_a_picked_folder_and_show_them() {
    let mut view_model = adopting(None);

    let outgoing = view_model.look_in_folder(PathBuf::from("/mnt/nas"));
    let query = Query::ListPlansOnPlace {
        folder: PathBuf::from("/mnt/nas"),
    };
    view_model.receive(Incoming::QueryAnswered {
        request_id: request_for(&outgoing, &query),
        result: QueryResult::PlansOnPlace {
            folder: PathBuf::from("/mnt/nas"),
            plans: vec![plan_on_nas()],
        },
    });

    assert_eq!(queries(&outgoing), vec![query]);
    assert_eq!(
        view_model.adoption.as_ref().unwrap().found,
        Some(vec![plan_on_nas()])
    );
    assert_eq!(view_model.section(), Section::Plans);
}

#[test]
fn should_make_a_drive_known_before_looking_on_it() {
    let mut view_model = adopting(None);

    let outgoing = view_model.look_on_drive(PathBuf::from("/media/anna/STICK"));
    let follow_ups = view_model.receive(Incoming::CommandAnswered {
        request_id: single_request(&outgoing),
        result: Ok(CommandAccepted::UsbDriveRegistered(device_id(7))),
    });

    assert!(matches!(
        outgoing.as_slice(),
        [Outgoing::Command { command: Command::RegisterUsbDrive { label, .. }, .. }] if label == "STICK"
    ));
    assert_eq!(
        queries(&follow_ups),
        vec![Query::ListPlansOnPlace {
            folder: PathBuf::from("/media/anna/STICK")
        }]
    );
}

#[test]
fn should_look_on_a_known_drive_at_once() {
    let mut view_model = adopting(Some(blue_stick()));

    let outgoing = view_model.look_on_drive(PathBuf::from("/media/anna/STICK"));

    assert_eq!(
        queries(&outgoing),
        vec![Query::ListPlansOnPlace {
            folder: PathBuf::from("/media/anna/STICK")
        }]
    );
}

#[test]
fn should_set_up_the_chosen_plan_and_close_once_done() {
    let mut view_model = adopting(None);
    let outgoing = view_model.look_in_folder(PathBuf::from("/mnt/nas"));
    view_model.receive(Incoming::QueryAnswered {
        request_id: single_request(&outgoing),
        result: QueryResult::PlansOnPlace {
            folder: PathBuf::from("/mnt/nas"),
            plans: vec![plan_on_nas()],
        },
    });
    view_model.choose_plan_to_adopt(plan_id(77));
    view_model
        .adoption
        .as_mut()
        .unwrap()
        .choose_folder(0, PathBuf::from("/home/bob/Pictures"));

    let outgoing = view_model.adopt_plan();
    view_model.receive(Incoming::CommandAnswered {
        request_id: single_request(&outgoing),
        result: Ok(CommandAccepted::PlanCreated(plan_id(77))),
    });

    assert!(matches!(
        outgoing.as_slice(),
        [Outgoing::Command { command: Command::AdoptPlan { adoption }, .. }]
            if adoption.plan_id == plan_id(77) && adoption.sources[0].folder == Path::new("/home/bob/Pictures")
    ));
    assert!(view_model.adoption.is_none());
}

#[test]
fn should_show_why_setting_up_was_refused() {
    let mut view_model = adopting(None);
    let outgoing = view_model.look_in_folder(PathBuf::from("/mnt/nas"));
    view_model.receive(Incoming::QueryAnswered {
        request_id: single_request(&outgoing),
        result: QueryResult::PlansOnPlace {
            folder: PathBuf::from("/mnt/nas"),
            plans: vec![plan_on_nas()],
        },
    });
    view_model.choose_plan_to_adopt(plan_id(77));
    view_model
        .adoption
        .as_mut()
        .unwrap()
        .choose_folder(0, PathBuf::from("/home/bob/Pictures"));

    let outgoing = view_model.adopt_plan();
    view_model.receive(Incoming::CommandAnswered {
        request_id: single_request(&outgoing),
        result: Err(CommandRejected {
            reason: RejectionReason::PlanAlreadySetUp,
        }),
    });

    let adoption = view_model.adoption.as_ref().unwrap();
    assert_eq!(adoption.rejection, Some(RejectionReason::PlanAlreadySetUp));
    assert!(!adoption.is_waiting);
}
