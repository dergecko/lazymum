//! One plan's past runs as a table, newest first.

use api::messages::RejectionReason;
use api::views::{BackupPlaceView, HistoryEntryView, OutcomeView};
use eframe::egui::{self, Color32, RichText};
use jiff::Timestamp;

use super::UserAction;
use super::home::problem_notice;
use super::tiles::{self, CARD_SPACING};
use crate::history::History;
use crate::localization::Localization;
use crate::text::{self, Describe, day_and_time, describe_destination, duration, size};
use crate::theme;

/// Failed files listed when pointing at a partly failed run, so the list fits on the screen.
pub(crate) const FAILED_FILES_SHOWN: usize = 20;

/// Draws the history and returns what the user did.
pub(crate) fn show(
    ui: &mut egui::Ui,
    history: &History,
    places: &[BackupPlaceView],
    rejection: Option<&RejectionReason>,
    now: Timestamp,
    localization: &Localization,
) -> Vec<UserAction> {
    let mut actions = Vec::new();
    if theme::back_link(ui, &localization.text("button-back-to-plans")) {
        actions.push(UserAction::CloseHistory);
    }
    ui.add_space(8.0);
    theme::page_header(
        ui,
        &localization.text_with(
            "history-heading",
            &[("plan", history.plan_name.clone().into())],
        ),
        &localization.text("history-explanation"),
    );
    ui.add_space(24.0);
    if let Some(rejection) = rejection {
        if problem_notice(ui, &rejection.describe(localization), localization) {
            actions.push(UserAction::DismissRejection);
        }
        ui.add_space(CARD_SPACING);
    }
    tiles::full_width_card(ui, |ui| {
        if history.entries().is_empty() {
            let text = if history.is_loading() {
                localization.text("history-loading")
            } else {
                localization.text("history-empty")
            };
            ui.label(RichText::new(text).color(theme::MUTED_TEXT));
            return;
        }
        egui::ScrollArea::horizontal().show(ui, |ui| {
            egui::Grid::new("history")
                .striped(true)
                .spacing([20.0, 10.0])
                .show(ui, |ui| {
                    for heading in [
                        "history-column-when",
                        "history-column-trigger",
                        "history-column-destination",
                        "history-column-result",
                        "history-column-files",
                        "history-column-copied",
                        "history-column-took",
                    ] {
                        ui.label(theme::caption(&localization.text(heading)));
                    }
                    ui.end_row();
                    for entry in history.entries() {
                        show_entry(ui, entry, places, now, localization);
                    }
                });
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if history.can_load_older_runs()
                && ui
                    .add(theme::quiet_button(localization.text("history-load-older")))
                    .clicked()
            {
                actions.push(UserAction::LoadOlderRuns);
            }
            if history.is_loading() {
                ui.spinner();
            }
        });
    });
    actions
}

fn show_entry(
    ui: &mut egui::Ui,
    entry: &HistoryEntryView,
    places: &[BackupPlaceView],
    now: Timestamp,
    localization: &Localization,
) {
    ui.label(day_and_time(entry.started_at, now, localization));
    ui.label(entry.trigger.describe(localization));
    ui.label(
        entry
            .destination
            .as_ref()
            .map_or_else(String::new, |destination| {
                describe_destination(destination, places, localization)
            }),
    );
    match &entry.outcome {
        Some(outcome) => {
            let result = ui.colored_label(outcome_color(ui, outcome), entry.describe(localization));
            if let OutcomeView::PartialFailure { failed_files } = outcome {
                result.on_hover_text(text::failed_files(
                    failed_files,
                    FAILED_FILES_SHOWN,
                    localization,
                ));
            } else if !entry.replaced_local_files.is_empty() {
                result.on_hover_text(format!(
                    "{}\n{}",
                    localization.text("history-sync-replaced"),
                    text::replaced_files(
                        &entry.replaced_local_files,
                        FAILED_FILES_SHOWN,
                        localization
                    )
                ));
            }
        }
        None => {
            ui.weak(localization.text("history-running"));
        }
    }
    match &entry.statistics {
        Some(statistics) => {
            ui.label(statistics.describe(localization));
            ui.label(size(statistics.bytes_copied, localization));
        }
        None => {
            ui.label("");
            ui.label("");
        }
    }
    let took = entry.finished_at.map_or_else(String::new, |finished_at| {
        let seconds = finished_at.duration_since(entry.started_at).as_secs();
        duration(u64::try_from(seconds).unwrap_or(0), localization)
    });
    ui.label(took);
    ui.end_row();
}

fn outcome_color(ui: &egui::Ui, outcome: &OutcomeView) -> Color32 {
    let visuals = ui.visuals();
    match outcome {
        OutcomeView::Success | OutcomeView::NothingChanged => theme::SUCCESS_TEXT,
        OutcomeView::Failed { .. } => visuals.error_fg_color,
        OutcomeView::PartialFailure { .. }
        | OutcomeView::Stopped
        | OutcomeView::Interrupted
        | OutcomeView::Skipped { .. } => visuals.warn_fg_color,
    }
}
