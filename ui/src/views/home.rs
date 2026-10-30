//! The plan list: one card per plan with its state, latest results and main button.

use api::ids::BackupPlanId;
use api::views::{
    BackupPlaceView, HistoryEntryView, NewestSnapshotView, OutcomeView, PlaceKindView,
    PlanHealthView, StatisticsView,
};
use eframe::egui::{self, Color32, ProgressBar, RichText};
use jiff::Timestamp;

use super::UserAction;
use super::tiles::{self, CARD_SPACING};
use crate::illustrations::{self, Illustration};
use crate::localization::Localization;
use crate::text::{
    self, Describe, day_and_time, describe_destination, describe_schedule, moment, remaining,
};
use crate::theme;
use crate::view_model::{PlanButton, PlanCard, PlanStatus, RunState, ViewModel};
use crate::views::history::FAILED_FILES_SHOWN;

/// Files listed in the message about what a sync replaced, the rest are counted.
const REPLACED_FILES_SHOWN: usize = 5;

/// The colour of one place's result: caramel backed up, terracotta failed, honey in between, coral running.
fn entry_color(entry: &HistoryEntryView) -> Color32 {
    match &entry.outcome {
        None => theme::ACCENT,
        Some(_) if entry.is_backed_up => theme::SUCCESS,
        Some(OutcomeView::Failed { .. }) => theme::FAILURE,
        Some(_) => theme::WARNING,
    }
}

/// The icon of a plan's state with its background.
fn status_badge(status: PlanStatus) -> (&'static str, Color32, Color32) {
    match status {
        PlanStatus::NotBackedUpYet => ("🕓", theme::IDLE, theme::SUBTLE),
        PlanStatus::Running => ("⟲", theme::ACCENT, theme::ACCENT_TINT),
        PlanStatus::BackedUp => ("✔", theme::SUCCESS, theme::SUCCESS_TINT),
        PlanStatus::NeedsAttention => ("!", theme::WARNING, theme::WARNING_TINT),
        PlanStatus::Failed => ("✖", theme::FAILURE, theme::FAILURE_TINT),
    }
}

/// Draws the plan list and returns what the user did.
pub(crate) fn show(ui: &mut egui::Ui, view_model: &ViewModel, now: Timestamp) -> Vec<UserAction> {
    let mut actions = Vec::new();
    let localization = &view_model.localization;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            theme::page_header(
                ui,
                &localization.text("home-heading"),
                &localization.text("home-explanation"),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::add_primary_button(ui, localization.text("home-new-plan")).clicked() {
                actions.push(UserAction::OpenWizard);
            }
            if theme::add_secondary_button(ui, localization.text("home-set-up-from-backup"))
                .clicked()
            {
                actions.push(UserAction::OpenAdoption);
            }
        });
    });
    ui.add_space(24.0);
    let problem = view_model
        .rejection
        .as_ref()
        .map(|rejection| rejection.describe(localization))
        .or_else(|| {
            view_model.unopened_folder.as_ref().map(|folder| {
                localization.text_with(
                    "home-unopened-folder",
                    &[("folder", folder.display().to_string().into())],
                )
            })
        });
    if let Some(problem) = problem {
        let dismissed = problem_notice(ui, &problem, localization);
        if dismissed {
            actions.push(UserAction::DismissRejection);
        }
        ui.add_space(CARD_SPACING);
    }
    if view_model.plans().is_empty() && no_plans_yet(ui, localization) {
        actions.push(UserAction::OpenWizard);
    }
    for card in view_model.plans() {
        tiles::full_width_card(ui, |ui| {
            show_card(
                ui,
                card,
                view_model.places(),
                now,
                &mut actions,
                localization,
            )
        });
        ui.add_space(CARD_SPACING - ui.spacing().item_spacing.y);
    }
    actions
}

/// Width and height of the bear shown while there are no plans.
const RESTING_BEAR_SIZE: f32 = 220.0;
/// Width of the text next to the bear.
const NO_PLANS_TEXT_WIDTH: f32 = 260.0;

/// The bear resting next to a button for the first plan, in the middle of the page. Returns whether it was clicked.
fn no_plans_yet(ui: &mut egui::Ui, localization: &Localization) -> bool {
    let width = RESTING_BEAR_SIZE + NO_PLANS_TEXT_WIDTH + 2.0 * ui.spacing().item_spacing.x;
    // About a third of the space is left above, which looks centred with the heading above it.
    ui.add_space(((ui.available_height() - RESTING_BEAR_SIZE) / 3.0).max(0.0));
    ui.horizontal(|ui| {
        ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
        illustrations::show(ui, Illustration::RestingBear, RESTING_BEAR_SIZE);
        ui.add_space(ui.spacing().item_spacing.x);
        ui.vertical(|ui| {
            ui.set_max_width(NO_PLANS_TEXT_WIDTH);
            ui.add_space(RESTING_BEAR_SIZE / 4.0);
            ui.label(
                RichText::new(localization.text("home-no-plans"))
                    .font(egui::FontId::new(theme::TITLE_SIZE + 2.0, theme::bold())),
            );
            ui.label(
                RichText::new(localization.text("home-no-plans-explanation"))
                    .color(theme::MUTED_TEXT),
            );
            ui.add_space(6.0);
            theme::add_primary_button(ui, localization.text("home-create-first-plan")).clicked()
        })
        .inner
    })
    .inner
}

/// A red block with the problem and a button to dismiss it. Returns whether it was dismissed.
pub(crate) fn problem_notice(
    ui: &mut egui::Ui,
    problem: &str,
    localization: &Localization,
) -> bool {
    theme::notice(ui, "⚠", theme::FAILURE_TEXT, theme::FAILURE_TINT, |ui| {
        ui.label(problem);
        ui.add(theme::quiet_button(localization.text("button-dismiss")))
            .clicked()
    })
}

fn show_card(
    ui: &mut egui::Ui,
    card: &PlanCard,
    places: &[BackupPlaceView],
    now: Timestamp,
    actions: &mut Vec<UserAction>,
    localization: &Localization,
) {
    let plan_id = card.plan.id;
    let status = card.status();
    ui.horizontal_top(|ui| {
        let (icon, color, fill) = status_badge(status);
        theme::icon_badge(ui, icon, color, fill, 48.0, true);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(
                RichText::new(&card.plan.settings.name)
                    .size(theme::TITLE_SIZE)
                    .strong(),
            );
            ui.horizontal_wrapped(|ui| {
                theme::chip(
                    ui,
                    "📅",
                    &describe_schedule(card.plan.settings.options.schedule.as_ref(), localization),
                    theme::TEXT,
                    theme::SUBTLE,
                );
                if let Some(ready_drive) = &card.ready_drive {
                    theme::chip(
                        ui,
                        "🔌",
                        &localization.text_with(
                            "plan-drive-ready",
                            &[("drive", ready_drive.label.clone().into())],
                        ),
                        theme::SUCCESS_TEXT,
                        theme::SUCCESS_TINT,
                    );
                }
                if let Some(waiting) = &card.plan.waiting_sync {
                    theme::chip(
                        ui,
                        "🔃",
                        &localization.text_with(
                            "plan-sync-waiting",
                            &[
                                ("computer", waiting.computer_name.clone().into()),
                                (
                                    "moment",
                                    day_and_time(waiting.backed_up_at, now, localization).into(),
                                ),
                            ],
                        ),
                        theme::WARNING_TEXT,
                        theme::WARNING_TINT,
                    );
                }
                if let Some(next_run_at) = card.plan.next_scheduled_run_at
                    && next_run_at > now
                {
                    ui.label(
                        RichText::new(localization.text_with(
                            "plan-next-backup",
                            &[(
                                "moment",
                                day_and_time(next_run_at, now, localization).into(),
                            )],
                        ))
                        .size(14.0)
                        .color(theme::MUTED_TEXT),
                    );
                }
            });
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            main_button(ui, card, actions, localization);
        });
    });
    if card.is_asking_to_sync_first {
        ui.add_space(6.0);
        sync_first_question(ui, card, actions, localization);
    }
    if !card.replaced_by_sync.is_empty() {
        ui.add_space(6.0);
        replaced_files_notice(ui, card, actions, localization);
    }
    ui.add_space(6.0);
    theme::inset(ui, |ui| latest_results(ui, card, places, localization));
    ui.add_space(2.0);
    ui.label(
        RichText::new(format!(
            "🔁  {}",
            localization.text_with(
                "plan-keeps",
                &[("count", card.plan.settings.options.versions_to_keep.into())],
            )
        ))
        .size(13.0)
        .color(theme::MUTED_TEXT),
    );
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        let edit = ui
            .add_enabled(
                card.run_state == RunState::Idle,
                theme::quiet_button(format!("✏  {}", localization.text("plan-edit"))),
            )
            .on_disabled_hover_text(localization.text("plan-edit-while-running"));
        if edit.clicked() {
            actions.push(UserAction::OpenEditor(plan_id));
        }
        if ui
            .add(theme::quiet_button(format!(
                "🗐  {}",
                localization.text("plan-history")
            )))
            .clicked()
        {
            actions.push(UserAction::OpenHistory(plan_id));
        }
        if ui
            .add(theme::quiet_button(format!(
                "🗁  {}",
                localization.text("plan-open-backup-folder")
            )))
            .clicked()
        {
            actions.push(UserAction::OpenBackupFolder(plan_id));
        }
    });
    if let Some(snapshots) = &card.newest_snapshots {
        show_newest_snapshots(ui, plan_id, snapshots, places, actions, localization);
    }
}

/// Asks whether to sync before backing up, while another computer's newer backup waits.
fn sync_first_question(
    ui: &mut egui::Ui,
    card: &PlanCard,
    actions: &mut Vec<UserAction>,
    localization: &Localization,
) {
    let plan_id = card.plan.id;
    let computer = card
        .plan
        .waiting_sync
        .as_ref()
        .map(|waiting| waiting.computer_name.clone())
        .unwrap_or_default();
    theme::notice(ui, "🔃", theme::WARNING_TEXT, theme::WARNING_TINT, |ui| {
        ui.label(
            localization.text_with("plan-sync-first-question", &[("computer", computer.into())]),
        );
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(theme::accent_button(localization.text("plan-sync")))
                .clicked()
            {
                actions.push(UserAction::SyncPlan(plan_id));
            }
            if ui
                .add(theme::quiet_button(
                    localization.text("plan-back-up-anyway"),
                ))
                .clicked()
            {
                actions.push(UserAction::BackUpAnyway(plan_id));
            }
            if ui
                .add(theme::quiet_button(localization.text("button-cancel")))
                .clicked()
            {
                actions.push(UserAction::CancelSyncQuestion(plan_id));
            }
        });
    });
}

/// Tells which files the last sync replaced that had changed on both computers, and where the replaced ones are.
fn replaced_files_notice(
    ui: &mut egui::Ui,
    card: &PlanCard,
    actions: &mut Vec<UserAction>,
    localization: &Localization,
) {
    let files = &card.replaced_by_sync;
    theme::notice(ui, "🔃", theme::WARNING_TEXT, theme::WARNING_TINT, |ui| {
        ui.label(localization.text_with("plan-sync-replaced", &[("count", files.len().into())]));
        ui.label(
            RichText::new(text::replaced_files(
                files,
                REPLACED_FILES_SHOWN,
                localization,
            ))
            .monospace(),
        );
        if ui
            .add(theme::quiet_button(localization.text("button-dismiss")))
            .clicked()
        {
            actions.push(UserAction::DismissReplacedFiles(card.plan.id));
        }
    });
}

/// The plan's main button, with starting over next to it while a backup can be resumed.
fn main_button(
    ui: &mut egui::Ui,
    card: &PlanCard,
    actions: &mut Vec<UserAction>,
    localization: &Localization,
) {
    let plan_id = card.plan.id;
    let button = card.button();
    let (icon, label) = match button {
        PlanButton::BackupNow => ("▶", "plan-backup-now"),
        PlanButton::Resume => ("▶", "plan-resume"),
        PlanButton::Starting => ("⟲", "plan-starting"),
        PlanButton::Stop => ("⏹", "plan-stop"),
        PlanButton::Stopping => ("⟲", "plan-stopping"),
    };
    let text = format!("{icon}  {}", localization.text(label));
    if ui
        .add_enabled(button.is_enabled(), theme::accent_button(text))
        .clicked()
    {
        actions.push(UserAction::PressPlanButton(plan_id));
    }
    if button == PlanButton::Resume
        && ui
            .add(theme::quiet_button(localization.text("plan-start-over")))
            .clicked()
    {
        actions.push(UserAction::StartOver(plan_id));
    }
    if card.plan.waiting_sync.is_some()
        && card.run_state == RunState::Idle
        && ui
            .add(theme::accent_button(format!(
                "🔃  {}",
                localization.text("plan-sync")
            )))
            .clicked()
    {
        actions.push(UserAction::SyncPlan(plan_id));
    }
}

/// The outcome of the latest run with its file counts, or the progress while running.
/// The newest result on each place, the places that failed in red, or the progress while running.
fn latest_results(
    ui: &mut egui::Ui,
    card: &PlanCard,
    places: &[BackupPlaceView],
    localization: &Localization,
) {
    ui.spacing_mut().item_spacing.y = 6.0;
    ui.label(theme::caption(&localization.text("plan-latest-heading")));
    if card.latest_entries.is_empty() {
        ui.label(
            RichText::new(localization.text("plan-not-backed-up-yet")).color(theme::MUTED_TEXT),
        );
    }
    if let PlanHealthView::NeedsAttention {
        backed_up_destinations,
        destinations,
    } = card.health
        && card.status() == PlanStatus::NeedsAttention
        && backed_up_destinations > 0
    {
        ui.label(
            RichText::new(localization.text_with(
                "plan-backed-up-to-some",
                &[
                    ("count", backed_up_destinations.into()),
                    ("total", destinations.into()),
                ],
            ))
            .color(theme::WARNING_TEXT)
            .strong(),
        );
    }
    for (index, entry) in card.latest_entries.iter().enumerate() {
        if index > 0 {
            ui.separator();
        }
        place_result(ui, entry, places, localization);
    }
    progress(ui, card, localization);
}

/// Shortest time a run's progress bar stays visible, so a quick backup is still noticed.
const MINIMUM_PROGRESS_SECONDS: f64 = 1.0;

/// The progress bar while the plan runs, kept full for a moment after a quick run. Returns whether it is shown.
fn progress(ui: &mut egui::Ui, card: &PlanCard, localization: &Localization) -> bool {
    let shown_since = egui::Id::new(("progress_shown_since", card.plan.id));
    let now = ui.input(|input| input.time);
    if card.run_state != RunState::Idle {
        ui.ctx().data_mut(|data| {
            data.get_temp_mut_or_insert_with(shown_since, || now);
        });
        let (fraction, text) = match &card.progress {
            Some(progress) => {
                let percent = format!("{:.0}", progress.percent_complete);
                let text = match progress.estimated_time_remaining_in_seconds {
                    Some(seconds) => localization.text_with(
                        "plan-progress-with-estimate",
                        &[
                            ("percent", percent.into()),
                            ("remaining", remaining(seconds, localization).into()),
                        ],
                    ),
                    None => localization.text_with("plan-progress", &[("percent", percent.into())]),
                };
                ((progress.percent_complete / 100.0) as f32, text)
            }
            None => (0.0, localization.text("plan-starting")),
        };
        progress_bar(ui, fraction, text);
        return true;
    }
    let Some(since) = ui.ctx().data(|data| data.get_temp::<f64>(shown_since)) else {
        return false;
    };
    let left = since + MINIMUM_PROGRESS_SECONDS - now;
    if left <= 0.0 {
        ui.ctx().data_mut(|data| data.remove::<f64>(shown_since));
        return false;
    }
    progress_bar(ui, 1.0, localization.text("plan-progress-done"));
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs_f64(left));
    true
}

fn progress_bar(ui: &mut egui::Ui, fraction: f32, text: String) {
    ui.add(
        ProgressBar::new(fraction)
            .fill(theme::ACCENT)
            .corner_radius(6.0)
            .text(text),
    );
}

/// Size of a place's name above its result, a little larger than the result.
const PLACE_NAME_SIZE: f32 = 17.0;

/// One place's newest result: its name with the file counts, and below it the outcome.
///
/// The outcome gets a line of its own, so a long error message wraps instead of running into the counts.
/// Returns the row with the name and the outcome, for checking the layout.
fn place_result(
    ui: &mut egui::Ui,
    entry: &HistoryEntryView,
    places: &[BackupPlaceView],
    localization: &Localization,
) -> (egui::Response, egui::Response) {
    let row = ui
        .horizontal(|ui| {
            let place = entry
                .destination
                .as_ref()
                .map_or_else(String::new, |destination| {
                    describe_destination(destination, places, localization)
                });
            let is_drive = entry.destination.as_ref().is_some_and(|destination| {
                places.iter().any(|place| {
                    place.id == destination.place_id && place.kind == PlaceKindView::UsbDrive
                })
            });
            let icon = if is_drive { "🖴" } else { "🗀" };
            ui.label(RichText::new(icon).size(16.0).color(entry_color(entry)));
            // The default font has no bold, so the name stands out by size and colour.
            ui.label(
                RichText::new(place)
                    .size(PLACE_NAME_SIZE)
                    .color(theme::TEXT)
                    .strong(),
            );
            if let Some(statistics) = &entry.statistics {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    file_counts(ui, statistics, localization);
                });
            }
        })
        .response;
    let color = entry_color(entry);
    let outcome = egui::Frame::new()
        .fill(theme::tint(color))
        .stroke(egui::Stroke::new(1.0, color.gamma_multiply(0.25)))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(localization.text_with(
                    "plan-latest",
                    &[
                        ("outcome", entry.describe(localization).into()),
                        ("moment", moment(entry.started_at, localization).into()),
                    ],
                ))
                .color(theme::text_shade(color)),
            )
        })
        .inner;
    let outcome = match &entry.outcome {
        Some(OutcomeView::PartialFailure { failed_files }) => outcome.on_hover_text(
            text::failed_files(failed_files, FAILED_FILES_SHOWN, localization),
        ),
        _ => outcome,
    };
    (row, outcome)
}

/// New, changed and deleted files as small white tags, laid out right to left.
fn file_counts(ui: &mut egui::Ui, statistics: &StatisticsView, localization: &Localization) {
    let counts = [
        (
            "🗑",
            statistics.files_deleted,
            "statistics-deleted",
            theme::FAINT_TEXT,
        ),
        (
            "✏",
            statistics.files_changed,
            "statistics-changed",
            theme::WARNING,
        ),
        (
            "✚",
            statistics.files_added,
            "statistics-new",
            theme::SUCCESS,
        ),
    ];
    for (icon, count, key, color) in counts {
        let text = localization.text_with(key, &[("count", count.into())]);
        egui::Frame::new()
            .fill(theme::SURFACE)
            .stroke(egui::Stroke::new(1.0, theme::FAINT_BORDER))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!("{icon} {text}"))
                        .size(14.0)
                        .color(color),
                );
            });
    }
}

fn show_newest_snapshots(
    ui: &mut egui::Ui,
    plan_id: BackupPlanId,
    snapshots: &[NewestSnapshotView],
    places: &[BackupPlaceView],
    actions: &mut Vec<UserAction>,
    localization: &Localization,
) {
    ui.separator();
    for snapshot in snapshots {
        ui.horizontal(|ui| {
            ui.label(describe_destination(
                &snapshot.destination,
                places,
                localization,
            ));
            match &snapshot.snapshot_folder {
                Some(snapshot_folder) => {
                    if ui.small_button(localization.text("button-open")).clicked() {
                        actions.push(UserAction::OpenFolder(snapshot_folder.clone()));
                    }
                }
                None if !snapshot.is_reachable => {
                    ui.weak(localization.text("snapshot-not-available"));
                }
                None => {
                    ui.weak(localization.text("snapshot-none-yet"));
                }
            }
        });
    }
    if ui.small_button(localization.text("button-close")).clicked() {
        actions.push(UserAction::CloseBackupFolders(plan_id));
    }
}

#[cfg(test)]
mod tests {
    use api::ids::{BackupPlaceId, BackupPlanId, ExecutionRecordId};
    use api::views::{DestinationView, FailureView, PlanOptionsView, TriggerView};
    use jiff::Timestamp;
    use uuid::Uuid;

    use super::*;

    fn failed_with_counts() -> HistoryEntryView {
        HistoryEntryView {
            id: ExecutionRecordId(Uuid::nil()),
            plan_id: BackupPlanId(Uuid::nil()),
            destination: Some(DestinationView {
                place_id: BackupPlaceId(Uuid::nil()),
                subfolder: None,
            }),
            trigger: TriggerView::Manual,
            started_at: Timestamp::UNIX_EPOCH,
            finished_at: Some(Timestamp::UNIX_EPOCH),
            resumed_from: None,
            outcome: Some(OutcomeView::Failed {
                reason: FailureView::InsufficientSpace {
                    required_bytes: 120_000_000_000,
                    available_bytes: 80_000_000_000,
                },
            }),
            is_backed_up: false,
            statistics: Some(StatisticsView {
                files_added: 12,
                files_changed: 4,
                files_deleted: 1,
                files_unchanged: 100,
                bytes_copied: 0,
            }),
            leaves_resumable_snapshot: false,
            is_unfinished_snapshot_discarded: false,
            replaced_local_files: Vec::new(),
        }
    }

    fn card(run_state: RunState) -> PlanCard {
        PlanCard {
            plan: api::views::PlanView {
                id: BackupPlanId(Uuid::nil()),
                settings: api::views::PlanSettingsView {
                    name: "Photos".to_string(),
                    source_folders: Vec::new(),
                    destinations: Vec::new(),
                    options: PlanOptionsView {
                        schedule: None,
                        versions_to_keep: 3,
                        usb_trigger_mode: api::views::UsbTriggerModeView::StartAtOnce,
                    },
                },
                is_enabled: true,
                next_scheduled_run_at: None,
                waiting_sync: None,
            },
            run_state,
            progress: None,
            latest_entries: Vec::new(),
            health: PlanHealthView::NotBackedUpYet,
            ready_drive: None,
            newest_snapshots: None,
            is_asking_to_sync_first: false,
            replaced_by_sync: Vec::new(),
        }
    }

    /// Whether a progress bar is shown for `card` in a frame at `seconds` on egui's clock.
    fn shows_progress_at(context: &egui::Context, seconds: f64, card: &PlanCard) -> bool {
        let mut is_shown = false;
        let input = egui::RawInput {
            time: Some(seconds),
            ..Default::default()
        };
        let mut output = context.run_ui(input, |ui| {
            is_shown = progress(ui, card, &Localization::default());
        });
        // Nothing is drawn, so the fonts the frame prepared are thrown away.
        output.textures_delta.clear();
        is_shown
    }

    #[test]
    fn should_keep_the_progress_of_a_quick_run_visible_for_a_moment() {
        let context = egui::Context::default();

        let while_starting = shows_progress_at(&context, 0.0, &card(RunState::Starting));
        let right_after = shows_progress_at(&context, 0.3, &card(RunState::Idle));
        let a_second_later = shows_progress_at(&context, 1.1, &card(RunState::Idle));

        assert!(
            while_starting,
            "the bar shows as soon as the button is pressed"
        );
        assert!(right_after, "a quick run still shows its bar");
        assert!(!a_second_later, "the bar is gone after a second");
    }

    #[test]
    fn should_show_no_progress_for_a_plan_that_did_not_run() {
        let context = egui::Context::default();

        assert!(!shows_progress_at(&context, 0.0, &card(RunState::Idle)));
    }

    #[test]
    fn should_put_a_long_outcome_below_the_file_counts() {
        let context = egui::Context::default();
        let mut rects = None;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(500.0, 800.0),
            )),
            ..Default::default()
        };

        let mut output = context.run_ui(input, |ui| {
            let (row, outcome) =
                place_result(ui, &failed_with_counts(), &[], &Localization::default());
            rects = Some((row.rect, outcome.rect));
        });
        // Nothing is drawn, so the fonts the frame prepared are thrown away.
        output.textures_delta.clear();

        let (row, outcome) = rects.expect("the result is shown");
        assert!(
            outcome.min.y >= row.max.y,
            "the outcome starts below the name and the counts"
        );
        assert!(outcome.max.x <= 500.0, "the outcome wraps within the width");
    }
}
