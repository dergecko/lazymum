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
        ui.heading("Backups");
        if ui.button("+ New backup plan").clicked() {
            actions.push(UserAction::OpenWizard);
        }
        if ui.button("Drives").clicked() {
            actions.push(UserAction::OpenDrives);
        }
    });
    let problem = view_model
        .rejection
        .as_ref()
        .map(|rejection| rejection.describe(localization))
        .or_else(|| {
            view_model
                .unopened_folder
                .as_ref()
                .map(|folder| format!("The file manager could not open {}.", folder.display()))
        });
    if let Some(problem) = problem {
        ui.horizontal(|ui| {
            ui.colored_label(ui.visuals().error_fg_color, problem);
            if ui.small_button("Dismiss").clicked() {
                actions.push(UserAction::DismissRejection);
            }
        });
    }
    if view_model.plans().is_empty() {
        ui.label("No backup plans yet.");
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
                || "Running".to_string(),
                |outcome| outcome.describe(localization),
            );
            let result = ui.label(format!(
                "{outcome}, {}",
                moment(entry.started_at, localization)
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
            ui.label("Not backed up yet");
        }
    }
    if let Some(ready_drive) = &card.ready_drive {
        ui.colored_label(
            ui.visuals().hyperlink_color,
            format!("{} connected, ready", ready_drive.label),
        );
    }
    if let Some(next_run_at) = card.plan.next_scheduled_run_at
        && next_run_at > now
    {
        ui.label(format!(
            "Next backup: {}",
            day_and_time(next_run_at, now, localization)
        ));
    }
    if let Some(progress) = &card.progress {
        let estimate = progress
            .estimated_time_remaining_in_seconds
            .map_or_else(String::new, |seconds| {
                format!(", {} left", remaining(seconds, localization))
            });
        ui.add(
            ProgressBar::new((progress.percent_complete / 100.0) as f32)
                .text(format!("{:.0} %{estimate}", progress.percent_complete)),
        );
    }
    ui.horizontal(|ui| {
        let button = card.button();
        let label = match button {
            PlanButton::BackupNow => "Backup Now",
            PlanButton::Resume => "Resume",
            PlanButton::Starting => "Starting…",
            PlanButton::Stop => "Stop",
            PlanButton::Stopping => "Stopping…",
        };
        if ui
            .add_enabled(button.is_enabled(), egui::Button::new(label))
            .clicked()
        {
            actions.push(UserAction::PressPlanButton(plan_id));
        }
        if button == PlanButton::Resume && ui.small_button("Start over").clicked() {
            actions.push(UserAction::StartOver(plan_id));
        }
        if ui.button("History").clicked() {
            actions.push(UserAction::OpenHistory(plan_id));
        }
        if ui.button("Open backup folder").clicked() {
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
                    if ui.small_button("Open").clicked() {
                        actions.push(UserAction::OpenFolder(snapshot_folder.clone()));
                    }
                }
                None if !snapshot.is_reachable => {
                    ui.weak("not available right now");
                }
                None => {
                    ui.weak("no finished backup yet");
                }
            }
        });
    }
    if ui.small_button("Close").clicked() {
        actions.push(UserAction::CloseBackupFolders(plan_id));
    }
}
