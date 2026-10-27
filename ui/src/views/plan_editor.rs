//! Changing a plan on one page: name, folders, destinations, schedule and versions together.

use api::ids::BackupPlanId;
use eframe::egui::{self, RichText};

use super::wizard::{
    destinations_section, name_field, schedule, source_folders_section, versions_section,
};
use super::{UserAction, tiles};
use crate::localization::Localization;
use crate::plan_editor::PlanEditor;
use crate::text::Describe;
use crate::theme;

/// Draws the editor. Form fields change the editor directly, the rest is returned as actions.
pub(crate) fn show(
    ui: &mut egui::Ui,
    editor: &mut PlanEditor,
    localization: &Localization,
) -> Vec<UserAction> {
    let mut actions = Vec::new();
    if theme::back_link(ui, &localization.text("button-back-to-plans")) {
        actions.push(UserAction::CloseEditor);
    }
    ui.add_space(8.0);
    theme::page_header(
        ui,
        &localization.text_with(
            "editor-heading",
            &[("plan", editor.plan_name.clone().into())],
        ),
        &localization.text("editor-explanation"),
    );
    ui.add_space(24.0);
    if !editor.shared_with.is_empty() {
        theme::notice(ui, "⚠", theme::WARNING, theme::WARNING_TINT, |ui| {
            ui.label(localization.text_with(
                "editor-shared",
                &[("plans", editor.shared_with.join(", ").into())],
            ));
        });
        ui.add_space(tiles::CARD_SPACING);
    }
    let can_save = editor.can_save();
    let mut deletion = Deletion {
        plan_id: editor.plan_id,
        plan_name: editor.plan_name.clone(),
        can_start: !editor.is_saving,
        is_confirming: editor.is_confirming_deletion,
        is_deleting: editor.is_deleting,
    };
    let is_saving = editor.is_saving;
    let Some(form) = editor.form.as_mut() else {
        tiles::full_width_card(ui, |ui| {
            ui.label(RichText::new(localization.text("editor-loading")).color(theme::MUTED_TEXT));
        });
        return actions;
    };
    tiles::full_width_card(ui, |ui| {
        name_field(ui, form, localization);
        section_heading(
            ui,
            "wizard-title-source-folders",
            "wizard-source-folders-explanation",
            localization,
        );
        actions.extend(source_folders_section(ui, form, localization));
        section_heading(
            ui,
            "wizard-title-destinations",
            "wizard-destinations-explanation",
            localization,
        );
        actions.extend(destinations_section(ui, form, localization));
        ui.label(
            RichText::new(localization.text("editor-removed-destinations"))
                .size(13.0)
                .color(theme::MUTED_TEXT),
        );
        section_heading(
            ui,
            "wizard-title-schedule",
            "wizard-schedule-explanation",
            localization,
        );
        schedule(ui, form, localization);
        section_heading(
            ui,
            "wizard-title-versions",
            "wizard-versions-explanation",
            localization,
        );
        versions_section(ui, form, localization);

        if let Some(rejection) = &form.rejection {
            ui.add_space(8.0);
            theme::notice(ui, "⚠", theme::FAILURE, theme::FAILURE_TINT, |ui| {
                ui.label(rejection.describe(localization));
            });
        }
        ui.add_space(12.0);
        ui.separator();
        if deletion.is_confirming {
            actions.extend(deletion_question(ui, &mut deletion, localization));
            return;
        }
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    deletion.can_start,
                    theme::danger_button(format!("🗑  {}", localization.text("editor-delete"))),
                )
                .clicked()
            {
                deletion.is_confirming = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if is_saving {
                    localization.text("editor-saving")
                } else {
                    format!("💾  {}", localization.text("editor-save"))
                };
                if ui
                    .add_enabled(can_save, theme::primary_button(label))
                    .clicked()
                {
                    actions.push(UserAction::SaveEdit);
                }
                if ui
                    .add(theme::quiet_button(localization.text("button-cancel")))
                    .clicked()
                {
                    actions.push(UserAction::CloseEditor);
                }
            });
        });
    });
    editor.is_confirming_deletion = deletion.is_confirming;
    actions
}

/// What the editor's card needs to know about deleting the plan, copied out while the form is borrowed.
struct Deletion {
    plan_id: BackupPlanId,
    plan_name: String,
    can_start: bool,
    is_confirming: bool,
    is_deleting: bool,
}

/// Asks whether the user means to delete the plan, in place of the Save and Cancel buttons.
fn deletion_question(
    ui: &mut egui::Ui,
    deletion: &mut Deletion,
    localization: &Localization,
) -> Vec<UserAction> {
    let mut actions = Vec::new();
    theme::notice(ui, "⚠", theme::FAILURE, theme::FAILURE_TINT, |ui| {
        ui.label(localization.text_with(
            "editor-delete-question",
            &[("plan", deletion.plan_name.clone().into())],
        ));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let label = if deletion.is_deleting {
                localization.text("editor-deleting")
            } else {
                format!("🗑  {}", localization.text("editor-delete-confirm"))
            };
            if ui
                .add_enabled(!deletion.is_deleting, theme::danger_button(label))
                .clicked()
            {
                actions.push(UserAction::DeletePlan(deletion.plan_id));
            }
            if ui
                .add_enabled(
                    !deletion.is_deleting,
                    theme::quiet_button(localization.text("button-cancel")),
                )
                .clicked()
            {
                deletion.is_confirming = false;
            }
        });
    });
    actions
}

/// A line between sections, the section's question and what it means.
fn section_heading(ui: &mut egui::Ui, title: &str, explanation: &str, localization: &Localization) {
    ui.add_space(12.0);
    ui.separator();
    ui.add_space(4.0);
    ui.label(
        RichText::new(localization.text(title))
            .size(theme::TITLE_SIZE)
            .strong(),
    );
    ui.label(RichText::new(localization.text(explanation)).color(theme::MUTED_TEXT));
    ui.add_space(4.0);
}
