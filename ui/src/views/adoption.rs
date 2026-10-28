//! Setting up a plan from a backup: where to look, which plan, and which folder here each of its folders is.

use eframe::egui::{self, DragValue, RichText};
use jiff::Timestamp;

use super::home::problem_notice;
use super::{FolderKind, UserAction, tiles};
use crate::adoption::Adoption;
use crate::localization::Localization;
use crate::text::{Describe, day_and_time};
use crate::theme;
use crate::wizard::MAXIMUM_VERSIONS_TO_KEEP;

/// Draws the screen. Form fields change it directly, the rest is returned as actions.
pub(crate) fn show(
    ui: &mut egui::Ui,
    adoption: &mut Adoption,
    now: Timestamp,
    localization: &Localization,
) -> Vec<UserAction> {
    let mut actions = Vec::new();
    if theme::back_link(ui, &localization.text("button-back-to-plans")) {
        actions.push(UserAction::CloseAdoption);
    }
    ui.add_space(8.0);
    theme::page_header(
        ui,
        &localization.text("adoption-heading"),
        &localization.text("adoption-explanation"),
    );
    ui.add_space(24.0);
    if let Some(rejection) = &adoption.rejection {
        if problem_notice(ui, &rejection.describe(localization), localization) {
            adoption.rejection = None;
        }
        ui.add_space(tiles::CARD_SPACING);
    }
    tiles::full_width_card(ui, |ui| {
        where_to_look(ui, adoption, &mut actions, localization)
    });
    ui.add_space(tiles::CARD_SPACING);
    if adoption.chosen.is_some() {
        tiles::full_width_card(ui, |ui| {
            chosen_plan(ui, adoption, &mut actions, localization)
        });
    } else if adoption.place.is_some() {
        tiles::full_width_card(ui, |ui| {
            found_plans(ui, adoption, now, &mut actions, localization)
        });
    }
    actions
}

fn where_to_look(
    ui: &mut egui::Ui,
    adoption: &Adoption,
    actions: &mut Vec<UserAction>,
    localization: &Localization,
) {
    ui.label(theme::caption(&localization.text("adoption-where")));
    if let Some(place) = &adoption.place {
        ui.label(place.folder().display().to_string());
    }
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                !adoption.is_waiting,
                theme::quiet_button(format!("🗁  {}", localization.text("adoption-pick-folder"))),
            )
            .clicked()
        {
            actions.push(UserAction::PickFolder(FolderKind::AdoptionPlace));
        }
        for drive in &adoption.drives {
            let name = drive
                .registered
                .as_ref()
                .map_or(&drive.volume_label, |place| &place.name);
            if ui
                .add_enabled(
                    !adoption.is_waiting,
                    theme::quiet_button(format!("🖴  {name}")),
                )
                .clicked()
            {
                actions.push(UserAction::LookOnDrive(drive.mount_path.clone()));
            }
        }
    });
}

fn found_plans(
    ui: &mut egui::Ui,
    adoption: &Adoption,
    now: Timestamp,
    actions: &mut Vec<UserAction>,
    localization: &Localization,
) {
    let Some(found) = &adoption.found else {
        ui.label(RichText::new(localization.text("adoption-looking")).color(theme::MUTED_TEXT));
        return;
    };
    if found.is_empty() {
        ui.label(RichText::new(localization.text("adoption-none-found")).color(theme::MUTED_TEXT));
        return;
    }
    ui.label(theme::caption(&localization.text("adoption-found")));
    for (index, plan) in found.iter().enumerate() {
        if index > 0 {
            ui.separator();
        }
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                let name = plan
                    .plan_name
                    .clone()
                    .unwrap_or_else(|| localization.text("adoption-unnamed-plan"));
                ui.label(RichText::new(name).size(theme::TITLE_SIZE).strong());
                let backup = match &plan.newest_backup {
                    Some(backup) => localization.text_with(
                        "adoption-newest-backup",
                        &[
                            (
                                "computer",
                                backup
                                    .computer_name
                                    .clone()
                                    .unwrap_or_else(|| {
                                        localization.text("adoption-unknown-computer")
                                    })
                                    .into(),
                            ),
                            (
                                "moment",
                                day_and_time(backup.backed_up_at, now, localization).into(),
                            ),
                            ("folders", backup.source_names.join(", ").into()),
                        ],
                    ),
                    None => localization.text("adoption-no-backup-yet"),
                };
                ui.label(RichText::new(backup).color(theme::MUTED_TEXT));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if plan.is_set_up_here {
                    ui.label(
                        RichText::new(localization.text("adoption-set-up-here"))
                            .color(theme::MUTED_TEXT),
                    );
                } else if ui
                    .add_enabled(
                        plan.newest_backup.is_some(),
                        theme::accent_button(localization.text("adoption-choose")),
                    )
                    .clicked()
                {
                    actions.push(UserAction::ChoosePlanToAdopt(plan.plan_id));
                }
            });
        });
    }
}

fn chosen_plan(
    ui: &mut egui::Ui,
    adoption: &mut Adoption,
    actions: &mut Vec<UserAction>,
    localization: &Localization,
) {
    let can_adopt = adoption.can_adopt();
    let is_waiting = adoption.is_waiting;
    let Some(chosen) = adoption.chosen.as_mut() else {
        return;
    };
    ui.label(theme::caption(&localization.text("adoption-name")));
    ui.add(egui::TextEdit::singleline(&mut chosen.name).desired_width(f32::INFINITY));
    ui.add_space(12.0);
    ui.label(theme::caption(&localization.text("adoption-folders")));
    ui.label(
        RichText::new(localization.text("adoption-folders-explanation")).color(theme::MUTED_TEXT),
    );
    for (index, (name, folder)) in chosen.folders.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(name).strong());
            ui.label("→");
            match folder {
                Some(folder) => ui.label(folder.display().to_string()),
                None => ui.label(
                    RichText::new(localization.text("adoption-folder-not-chosen"))
                        .color(theme::MUTED_TEXT),
                ),
            };
            if ui
                .add(theme::quiet_button(
                    localization.text("adoption-choose-folder"),
                ))
                .clicked()
            {
                actions.push(UserAction::PickFolder(FolderKind::AdoptionSource(index)));
            }
        });
    }
    ui.add_space(12.0);
    ui.label(theme::caption(&localization.text("adoption-versions")));
    ui.add(DragValue::new(&mut chosen.versions_to_keep).range(1..=MAXIMUM_VERSIONS_TO_KEEP));
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        let label = if is_waiting {
            localization.text("adoption-setting-up")
        } else {
            localization.text("adoption-set-up")
        };
        if ui
            .add_enabled(can_adopt, theme::primary_button(label))
            .clicked()
        {
            actions.push(UserAction::AdoptPlan);
        }
    });
    ui.label(RichText::new(localization.text("adoption-after")).color(theme::MUTED_TEXT));
}
