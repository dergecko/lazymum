//! The plan list: one card per plan with its state and main button.

use eframe::egui::{self, ProgressBar, RichText};

use super::UserAction;
use crate::text::{Describe, moment, remaining};
use crate::view_model::{PlanButton, PlanCard, ViewModel};

/// Draws the plan list and returns what the user did.
pub(crate) fn show(ui: &mut egui::Ui, view_model: &ViewModel) -> Vec<UserAction> {
    let mut actions = Vec::new();
    ui.horizontal(|ui| {
        ui.heading("Backups");
        if ui.button("+ New backup plan").clicked() {
            actions.push(UserAction::OpenWizard);
        }
    });
    if let Some(rejection) = &view_model.rejection {
        ui.horizontal(|ui| {
            ui.colored_label(ui.visuals().error_fg_color, rejection.describe());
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
            show_card(ui, card, &mut actions);
        });
    }
    actions
}

fn show_card(ui: &mut egui::Ui, card: &PlanCard, actions: &mut Vec<UserAction>) {
    let plan_id = card.plan.id;
    ui.label(RichText::new(&card.plan.settings.name).strong());
    match &card.latest_entry {
        Some(entry) => {
            let outcome = entry
                .outcome
                .as_ref()
                .map_or_else(|| "Running".to_string(), Describe::describe);
            ui.label(format!("{outcome}, {}", moment(entry.started_at)));
        }
        None => {
            ui.label("Not backed up yet");
        }
    }
    if let Some(progress) = &card.progress {
        let estimate = progress
            .estimated_time_remaining_in_seconds
            .map_or_else(String::new, |seconds| {
                format!(", {} left", remaining(seconds))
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
    });
}
