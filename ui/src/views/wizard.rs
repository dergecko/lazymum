//! The new-plan wizard, one screen per step.

use std::path::PathBuf;

use api::views::{MAXIMUM_VERSIONS_TO_KEEP, PlaceKindView, UsbTriggerModeView};
use eframe::egui::{self, Color32, CornerRadius, DragValue, Margin, RichText, Stroke};

use super::{FolderKind, UserAction, tiles};
use crate::localization::Localization;
use crate::text::{Describe, WEEKDAYS, describe_schedule};
use crate::theme;
use crate::wizard::{ChosenPlace, PlaceChoice, ScheduleChoice, Wizard, WizardStep};

/// How many steps the wizard has.
const STEP_COUNT: usize = 5;

/// Draws the current step. Form fields change the wizard directly, the rest is returned as actions.
pub(crate) fn show(
    ui: &mut egui::Ui,
    wizard: &mut Wizard,
    localization: &Localization,
) -> Vec<UserAction> {
    let mut actions = Vec::new();
    if theme::back_link(ui, &localization.text("button-back-to-plans")) {
        actions.push(UserAction::CloseWizard);
    }
    ui.add_space(8.0);
    theme::page_header(
        ui,
        &localization.text("wizard-heading"),
        &localization.text("wizard-explanation"),
    );
    ui.add_space(24.0);
    tiles::full_width_card(ui, |ui| {
        let (number, title, explanation) = match wizard.step {
            WizardStep::SourceFolders => (
                1,
                "wizard-title-source-folders",
                "wizard-source-folders-explanation",
            ),
            WizardStep::Destinations => (
                2,
                "wizard-title-destinations",
                "wizard-destinations-explanation",
            ),
            WizardStep::Schedule => (3, "wizard-title-schedule", "wizard-schedule-explanation"),
            WizardStep::VersionsToKeep => {
                (4, "wizard-title-versions", "wizard-versions-explanation")
            }
            WizardStep::Summary => (5, "wizard-title-summary", "wizard-summary-explanation"),
        };
        step_progress(ui, number);
        ui.add_space(8.0);
        ui.label(theme::caption(
            &localization.text_with("wizard-step", &[("number", number.into())]),
        ));
        ui.label(
            RichText::new(localization.text(title))
                .size(theme::TITLE_SIZE)
                .strong(),
        );
        ui.label(RichText::new(localization.text(explanation)).color(theme::MUTED_TEXT));
        ui.add_space(12.0);

        match wizard.step {
            WizardStep::SourceFolders => {
                actions.extend(source_folders_section(ui, wizard, localization));
            }
            WizardStep::Destinations => {
                actions.extend(destinations_section(ui, wizard, localization));
            }
            WizardStep::Schedule => schedule(ui, wizard, localization),
            WizardStep::VersionsToKeep => versions_section(ui, wizard, localization),
            WizardStep::Summary => summary(ui, wizard, localization),
        }

        if let Some(rejection) = &wizard.rejection {
            ui.add_space(8.0);
            theme::notice(ui, "⚠", theme::FAILURE_TEXT, theme::FAILURE_TINT, |ui| {
                ui.label(rejection.describe(localization));
            });
        }

        ui.add_space(12.0);
        ui.separator();
        ui.horizontal(|ui| {
            if wizard.step != WizardStep::SourceFolders
                && ui.button(localization.text("wizard-back")).clicked()
            {
                wizard.back();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let can_go_next = wizard.can_go_next();
                if wizard.step == WizardStep::Summary {
                    let label = if wizard.is_creating {
                        localization.text("wizard-creating")
                    } else {
                        format!("💾  {}", localization.text("wizard-create"))
                    };
                    if ui
                        .add_enabled(can_go_next, theme::primary_button(label))
                        .clicked()
                    {
                        actions.push(UserAction::CreatePlan);
                    }
                } else if ui
                    .add_enabled(
                        can_go_next,
                        theme::primary_button(localization.text("wizard-next")),
                    )
                    .clicked()
                {
                    wizard.next();
                }
                if ui
                    .add(theme::quiet_button(localization.text("button-cancel")))
                    .clicked()
                {
                    actions.push(UserAction::CloseWizard);
                }
            });
        });
    });
    actions
}

/// The folders to back up, with a button asking for another one.
pub(super) fn source_folders_section(
    ui: &mut egui::Ui,
    form: &mut Wizard,
    localization: &Localization,
) -> Option<UserAction> {
    folder_list(ui, &mut form.source_folders, "🗀", theme::ACCENT);
    ui.button(localization.text("wizard-add-folder"))
        .clicked()
        .then_some(UserAction::PickFolder(FolderKind::SourceFolder))
}

/// The places to back up to, with a menu of saved places and a button for a new folder.
pub(super) fn destinations_section(
    ui: &mut egui::Ui,
    form: &mut Wizard,
    localization: &Localization,
) -> Option<UserAction> {
    chosen_place_list(ui, form, localization);
    ui.horizontal(|ui| {
        let places_to_add = form.places_to_add();
        ui.add_enabled_ui(!places_to_add.is_empty(), |ui| {
            ui.menu_button(localization.text("wizard-add-place"), |ui| {
                for place in places_to_add {
                    let label = format!("{}  {}", place_icon(&place.kind), place.name);
                    if ui.button(label).clicked() {
                        form.add_place(place);
                        ui.close();
                    }
                }
            });
        });
        ui.button(localization.text("wizard-add-new-folder"))
            .clicked()
            .then_some(UserAction::PickFolder(FolderKind::Destination))
    })
    .inner
}

/// The icon of a kind of place.
fn place_icon(kind: &PlaceKindView) -> &'static str {
    match kind {
        PlaceKindView::Folder { .. } => "🗀",
        PlaceKindView::UsbDrive => "🖴",
    }
}

/// A chosen place in words, e.g. `NAS`, `Blue stick, folder Photos` or the path of a new folder.
fn chosen_place_text(chosen: &ChosenPlace, localization: &Localization) -> String {
    match &chosen.place {
        PlaceChoice::NewFolder(path) => path.display().to_string(),
        PlaceChoice::Saved(place) => match chosen.subfolder() {
            Some(subfolder) => localization.text_with(
                "destination-in-place",
                &[
                    ("place", place.name.clone().into()),
                    ("subfolder", subfolder.into()),
                ],
            ),
            None => place.name.clone(),
        },
    }
}

/// How many backups are kept, with an example of what that means.
pub(super) fn versions_section(ui: &mut egui::Ui, form: &mut Wizard, localization: &Localization) {
    ui.horizontal(|ui| {
        ui.label(localization.text("wizard-keep-the-last"));
        ui.add(DragValue::new(&mut form.versions_to_keep).range(1..=MAXIMUM_VERSIONS_TO_KEEP));
        ui.label(localization.text("wizard-backups"));
    });
    ui.add_space(4.0);
    theme::notice(ui, "ℹ", theme::ACCENT_TEXT, theme::ACCENT_TINT, |ui| {
        ui.label(localization.text_with(
            "wizard-versions-example",
            &[
                ("count", form.versions_to_keep.into()),
                ("next", (u32::from(form.versions_to_keep) + 1).into()),
            ],
        ));
    });
}

/// The plan's name in a large field.
pub(super) fn name_field(ui: &mut egui::Ui, form: &mut Wizard, localization: &Localization) {
    let mut name = form.name(localization);
    ui.label(RichText::new(localization.text("wizard-name")).strong());
    if ui
        .add(
            egui::TextEdit::singleline(&mut name)
                .font(egui::FontId::proportional(18.0))
                .margin(Margin::symmetric(12, 10))
                .desired_width(f32::INFINITY),
        )
        .changed()
    {
        form.set_name(name);
    }
}

/// A bar of one segment per step, coral up to the current one.
fn step_progress(ui: &mut egui::Ui, current: usize) {
    let gap = 6.0;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 4.0), egui::Sense::hover());
    let segment = (width - gap * (STEP_COUNT - 1) as f32) / STEP_COUNT as f32;
    for index in 0..STEP_COUNT {
        let left = rect.left() + index as f32 * (segment + gap);
        let part =
            egui::Rect::from_min_size(egui::pos2(left, rect.top()), egui::vec2(segment, 4.0));
        let color = if index < current {
            theme::PRIMARY
        } else {
            theme::BORDER
        };
        ui.painter().rect_filled(part, CornerRadius::same(2), color);
    }
}

/// A chosen item as a tinted row with an icon, like a selected tile.
fn chosen_row<R>(
    ui: &mut egui::Ui,
    icon: &str,
    color: Color32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.06))
        .stroke(Stroke::new(1.0, color))
        .corner_radius(CornerRadius::same(theme::WIDGET_CORNER_RADIUS))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon).size(18.0).color(color));
                add_contents(ui)
            })
            .inner
        })
        .inner
}

/// A button removing a chosen item, at the right end of its row. Returns whether it was clicked.
fn remove_button(ui: &mut egui::Ui) -> bool {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.add(theme::quiet_button("✖")).clicked()
    })
    .inner
}

/// Lists folders, each with a button removing it.
fn folder_list(ui: &mut egui::Ui, folders: &mut Vec<PathBuf>, icon: &str, color: Color32) {
    let mut removed = None;
    for (index, folder) in folders.iter().enumerate() {
        chosen_row(ui, icon, color, |ui| {
            ui.label(folder.display().to_string());
            if remove_button(ui) {
                removed = Some(index);
            }
        });
    }
    if let Some(index) = removed {
        folders.remove(index);
    }
}

/// Space kept for the button removing a chosen place.
const REMOVE_BUTTON_ROOM: f32 = 56.0;
/// Width of the field for the folder inside a saved place.
const SUBFOLDER_FIELD_WIDTH: f32 = 220.0;

/// Lists the chosen places, saved ones with the folder inside them, each with a button removing it.
fn chosen_place_list(ui: &mut egui::Ui, form: &mut Wizard, localization: &Localization) {
    let mut removed = None;
    for (index, chosen) in form.chosen_places.iter_mut().enumerate() {
        let icon = match &chosen.place {
            PlaceChoice::Saved(place) => place_icon(&place.kind),
            PlaceChoice::NewFolder(_) => "🗀",
        };
        chosen_row(ui, icon, theme::ACCENT, |ui| {
            match &chosen.place {
                PlaceChoice::Saved(place) => {
                    // The width the remove button needs is kept free, so a long path can't push the field under it.
                    let width = ui.available_width() - REMOVE_BUTTON_ROOM;
                    ui.allocate_ui(egui::vec2(width, 0.0), |ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&place.name).strong());
                                if let PlaceKindView::Folder { path } = &place.kind {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(path.display().to_string())
                                                .color(theme::MUTED_TEXT),
                                        )
                                        .truncate(),
                                    );
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(localization.text("wizard-place-subfolder"))
                                        .color(theme::MUTED_TEXT),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut chosen.subfolder)
                                        .hint_text(localization.text("wizard-place-subfolder-hint"))
                                        .desired_width(SUBFOLDER_FIELD_WIDTH),
                                );
                            });
                        });
                    });
                }
                PlaceChoice::NewFolder(path) => {
                    ui.label(path.display().to_string());
                    ui.label(
                        RichText::new(localization.text("wizard-new-folder-note"))
                            .color(theme::MUTED_TEXT),
                    );
                }
            }
            if remove_button(ui) {
                removed = Some(index);
            }
        });
    }
    if let Some(index) = removed {
        form.chosen_places.remove(index);
    }
}

pub(super) fn schedule(ui: &mut egui::Ui, wizard: &mut Wizard, localization: &Localization) {
    if wizard.has_usb_drive() {
        theme::notice(ui, "🔌", theme::SUCCESS_TEXT, theme::SUCCESS_TINT, |ui| {
            ui.label(RichText::new(localization.text("wizard-when-plugged-in")).strong());
            ui.horizontal(|ui| {
                ui.radio_value(
                    &mut wizard.usb_trigger_mode,
                    UsbTriggerModeView::StartAtOnce,
                    localization.text("wizard-start-at-once"),
                );
                ui.radio_value(
                    &mut wizard.usb_trigger_mode,
                    UsbTriggerModeView::AskFirst,
                    localization.text("wizard-ask-first"),
                );
            });
        });
        ui.add_space(8.0);
    }
    ui.radio_value(
        &mut wizard.schedule_choice,
        ScheduleChoice::Manual,
        localization.text("wizard-manual"),
    );
    ui.horizontal(|ui| {
        ui.radio_value(
            &mut wizard.schedule_choice,
            ScheduleChoice::Daily,
            localization.text("wizard-daily"),
        );
        if wizard.schedule_choice == ScheduleChoice::Daily {
            time_of_day(ui, wizard);
        }
    });
    ui.horizontal(|ui| {
        ui.radio_value(
            &mut wizard.schedule_choice,
            ScheduleChoice::Weekly,
            localization.text("wizard-weekly"),
        );
        if wizard.schedule_choice == ScheduleChoice::Weekly {
            for (weekday, key) in WEEKDAYS {
                let mut is_chosen = wizard.weekdays.contains(&weekday);
                if ui
                    .toggle_value(&mut is_chosen, localization.text(key))
                    .changed()
                {
                    if is_chosen {
                        wizard.weekdays.push(weekday);
                    } else {
                        wizard.weekdays.retain(|chosen| *chosen != weekday);
                    }
                }
            }
            ui.label(localization.text("wizard-at"));
            time_of_day(ui, wizard);
        }
    });
    ui.horizontal(|ui| {
        ui.radio_value(
            &mut wizard.schedule_choice,
            ScheduleChoice::EveryNumberOfHours,
            localization.text("wizard-every"),
        );
        ui.add_enabled(
            wizard.schedule_choice == ScheduleChoice::EveryNumberOfHours,
            DragValue::new(&mut wizard.hours).range(1..=24),
        );
        ui.label(localization.text("wizard-hours"));
    });
}

fn time_of_day(ui: &mut egui::Ui, wizard: &mut Wizard) {
    ui.add(DragValue::new(&mut wizard.time_of_day.hour).range(0..=23));
    ui.label(":");
    ui.add(
        DragValue::new(&mut wizard.time_of_day.minute)
            .range(0..=59)
            .custom_formatter(|minute, _| format!("{minute:02}")),
    );
}

fn summary(ui: &mut egui::Ui, wizard: &mut Wizard, localization: &Localization) {
    name_field(ui, wizard, localization);
    ui.add_space(8.0);
    let join = |folders: &[PathBuf]| {
        folders
            .iter()
            .map(|folder| folder.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let new_plan = wizard.new_plan(localization);
    theme::inset(ui, |ui| {
        egui::Grid::new("summary")
            .num_columns(2)
            .spacing([24.0, 10.0])
            .show(ui, |ui| {
                ui.label(theme::caption(
                    &localization.text("wizard-summary-backs-up"),
                ));
                ui.label(join(&wizard.source_folders));
                ui.end_row();
                ui.label(theme::caption(&localization.text("wizard-summary-to")));
                let destinations: Vec<String> = wizard
                    .chosen_places
                    .iter()
                    .map(|chosen| chosen_place_text(chosen, localization))
                    .collect();
                ui.label(destinations.join(", "));
                ui.end_row();
                ui.label(theme::caption(&localization.text("wizard-summary-when")));
                ui.label(describe_schedule(
                    new_plan.options.schedule.as_ref(),
                    localization,
                ));
                ui.end_row();
                ui.label(theme::caption(&localization.text("wizard-summary-keeps")));
                ui.label(localization.text_with(
                    "wizard-summary-versions",
                    &[("count", wizard.versions_to_keep.into())],
                ));
                ui.end_row();
            });
    });
}
