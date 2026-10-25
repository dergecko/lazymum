//! The plan list: one card per plan with its state and main button.

use api::ids::BackupPlanId;
use api::views::{NewestSnapshotView, OutcomeView};
use eframe::egui::{self, ProgressBar, RichText};
use jiff::Timestamp;

use super::UserAction;
use crate::localization::Localization;
use crate::text::{self, Describe, day_and_time, moment, remaining};
use crate::view_model::{PlanButton, PlanCard, ViewModel};
use crate::views::history::FAILED_FILES_SHOWN;

/// Draws the plan list and returns what the user did.
pub(crate) fn show(ui: &mut egui::Ui, view_model: &ViewModel, now: Timestamp) -> Vec<UserAction> {
    let mut actions = Vec::new();
    let localization = &view_model.localization;
    ui.horizontal(|ui| {
        ui.heading(localization.text("home-heading"));
        if ui.button(localization.text("home-new-plan")).clicked() {
            actions.push(UserAction::OpenWizard);
        }
        if ui.button(localization.text("home-drives")).clicked() {
            actions.push(UserAction::OpenDrives);
        }
        if ui.button(localization.text("home-settings")).clicked() {
            actions.push(UserAction::OpenSettings);
        }
    });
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
        ui.horizontal(|ui| {
            ui.colored_label(ui.visuals().error_fg_color, problem);
            if ui
                .small_button(localization.text("button-dismiss"))
                .clicked()
            {
                actions.push(UserAction::DismissRejection);
            }
        });
    }
    if view_model.plans().is_empty() {
        ui.label(localization.text("home-no-plans"));
    }
    for card in view_model.plans() {
        ui.add_space(8.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            show_card(ui, card, now, &mut actions, localization);
        });
    }
    actions
}

fn show_card(
    ui: &mut egui::Ui,
    card: &PlanCard,
    now: Timestamp,
    actions: &mut Vec<UserAction>,
    localization: &Localization,
) {
    let plan_id = card.plan.id;
    ui.label(RichText::new(&card.plan.settings.name).strong());
    match &card.latest_entry {
        Some(entry) => {
            let outcome = entry.outcome.as_ref().map_or_else(
                || localization.text("plan-running"),
                |outcome| outcome.describe(localization),
            );
            let result = ui.label(localization.text_with(
                "plan-latest",
                &[
                    ("outcome", outcome.into()),
                    ("moment", moment(entry.started_at, localization).into()),
                ],
            ));
            if let Some(OutcomeView::PartialFailure { failed_files }) = &entry.outcome {
                result.on_hover_text(text::failed_files(
                    failed_files,
                    FAILED_FILES_SHOWN,
                    localization,
                ));
            }
        }
        None => {
            ui.label(localization.text("plan-not-backed-up-yet"));
        }
    }
    if let Some(ready_drive) = &card.ready_drive {
        ui.colored_label(
            ui.visuals().hyperlink_color,
            localization.text_with(
                "plan-drive-ready",
                &[("drive", ready_drive.label.clone().into())],
            ),
        );
    }
    if let Some(next_run_at) = card.plan.next_scheduled_run_at
        && next_run_at > now
    {
        ui.label(localization.text_with(
            "plan-next-backup",
            &[(
                "moment",
                day_and_time(next_run_at, now, localization).into(),
            )],
        ));
    }
    if let Some(progress) = &card.progress {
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
        ui.add(ProgressBar::new((progress.percent_complete / 100.0) as f32).text(text));
    }
    ui.horizontal(|ui| {
        let button = card.button();
        let label = match button {
            PlanButton::BackupNow => "plan-backup-now",
            PlanButton::Resume => "plan-resume",
            PlanButton::Starting => "plan-starting",
            PlanButton::Stop => "plan-stop",
            PlanButton::Stopping => "plan-stopping",
        };
        if ui
            .add_enabled(
                button.is_enabled(),
                egui::Button::new(localization.text(label)),
            )
            .clicked()
        {
            actions.push(UserAction::PressPlanButton(plan_id));
        }
        if button == PlanButton::Resume
            && ui
                .small_button(localization.text("plan-start-over"))
                .clicked()
        {
            actions.push(UserAction::StartOver(plan_id));
        }
        if ui.button(localization.text("plan-history")).clicked() {
            actions.push(UserAction::OpenHistory(plan_id));
        }
        if ui
            .button(localization.text("plan-open-backup-folder"))
            .clicked()
        {
            actions.push(UserAction::OpenBackupFolder(plan_id));
        }
    });
    if let Some(snapshots) = &card.newest_snapshots {
        show_newest_snapshots(ui, plan_id, snapshots, actions, localization);
    }
}

fn show_newest_snapshots(
    ui: &mut egui::Ui,
    plan_id: BackupPlanId,
    snapshots: &[NewestSnapshotView],
    actions: &mut Vec<UserAction>,
    localization: &Localization,
) {
    ui.separator();
    for snapshot in snapshots {
        ui.horizontal(|ui| {
            ui.label(snapshot.destination.describe(localization));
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
