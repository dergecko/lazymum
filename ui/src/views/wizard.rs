//! The new-plan wizard, one screen per step.

use std::path::PathBuf;

use api::views::{UsbTriggerModeView, WeekdayView};
use eframe::egui::{self, DragValue, RichText};

use super::{FolderKind, UserAction};
use crate::localization::Localization;
use crate::text::Describe;
use crate::wizard::{MAXIMUM_VERSIONS_TO_KEEP, ScheduleChoice, Wizard, WizardStep};

/// The weekdays with the keys of their abbreviations.
const WEEKDAYS: [(WeekdayView, &str); 7] = [
    (WeekdayView::Monday, "weekday-monday"),
    (WeekdayView::Tuesday, "weekday-tuesday"),
    (WeekdayView::Wednesday, "weekday-wednesday"),
    (WeekdayView::Thursday, "weekday-thursday"),
    (WeekdayView::Friday, "weekday-friday"),
    (WeekdayView::Saturday, "weekday-saturday"),
    (WeekdayView::Sunday, "weekday-sunday"),
];

/// Draws the current step. Form fields change the wizard directly, the rest is returned as actions.
pub(crate) fn show(
    ui: &mut egui::Ui,
    wizard: &mut Wizard,
    localization: &Localization,
) -> Vec<UserAction> {
    let mut actions = Vec::new();
    ui.heading(localization.text("wizard-heading"));
    let (number, title) = match wizard.step {
        WizardStep::SourceFolders => (1, "wizard-title-source-folders"),
        WizardStep::Destinations => (2, "wizard-title-destinations"),
        WizardStep::Schedule => (3, "wizard-title-schedule"),
        WizardStep::VersionsToKeep => (4, "wizard-title-versions"),
        WizardStep::Summary => (5, "wizard-title-summary"),
    };
    let step = localization.text_with(
        "wizard-step",
        &[
            ("number", number.into()),
            ("title", localization.text(title).into()),
        ],
    );
    ui.label(RichText::new(step).strong());
    ui.add_space(8.0);

    match wizard.step {
        WizardStep::SourceFolders => {
            folder_list(ui, &mut wizard.source_folders);
            if ui.button(localization.text("wizard-add-folder")).clicked() {
                actions.push(UserAction::PickFolder(FolderKind::SourceFolder));
            }
        }
        WizardStep::Destinations => {
            folder_list(ui, &mut wizard.destinations);
            drive_list(ui, wizard, localization);
            ui.horizontal(|ui| {
                if ui.button(localization.text("wizard-add-folder")).clicked() {
                    actions.push(UserAction::PickFolder(FolderKind::Destination));
                }
                let drives_to_add = wizard.drives_to_add();
                ui.add_enabled_ui(!drives_to_add.is_empty(), |ui| {
                    ui.menu_button(localization.text("wizard-add-drive"), |ui| {
                        for drive in drives_to_add {
                            if ui.button(&drive.label).clicked() {
                                wizard.add_drive(drive);
                                ui.close();
                            }
                        }
                    });
                });
            });
            ui.label(localization.text("wizard-destinations-explanation"));
        }
        WizardStep::Schedule => schedule(ui, wizard, localization),
        WizardStep::VersionsToKeep => {
            ui.horizontal(|ui| {
                ui.label(localization.text("wizard-keep-the-last"));
                ui.add(
                    DragValue::new(&mut wizard.versions_to_keep)
                        .range(1..=MAXIMUM_VERSIONS_TO_KEEP),
                );
                ui.label(localization.text("wizard-backups"));
            });
            ui.label(localization.text("wizard-versions-explanation"));
        }
        WizardStep::Summary => summary(ui, wizard, localization),
    }

    if let Some(rejection) = &wizard.rejection {
        ui.add_space(8.0);
        ui.colored_label(
            ui.visuals().error_fg_color,
            rejection.describe(localization),
        );
    }

    ui.add_space(16.0);
    ui.horizontal(|ui| {
        if wizard.step != WizardStep::SourceFolders
            && ui.button(localization.text("wizard-back")).clicked()
        {
            wizard.back();
        }
        if ui.button(localization.text("button-cancel")).clicked() {
            actions.push(UserAction::CloseWizard);
        }
        let can_go_next = wizard.can_go_next();
        if wizard.step == WizardStep::Summary {
            let label = if wizard.is_creating {
                localization.text("wizard-creating")
            } else {
                localization.text("wizard-create")
            };
            if ui
                .add_enabled(can_go_next, egui::Button::new(label))
                .clicked()
            {
                actions.push(UserAction::CreatePlan);
            }
        } else if ui
            .add_enabled(
                can_go_next,
                egui::Button::new(localization.text("wizard-next")),
            )
            .clicked()
        {
            wizard.next();
        }
    });
    actions
}

/// Lists folders, each with a button removing it.
fn folder_list(ui: &mut egui::Ui, folders: &mut Vec<PathBuf>) {
    let mut removed = None;
    for (index, folder) in folders.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(folder.display().to_string());
            if ui.small_button("×").clicked() {
                removed = Some(index);
            }
        });
    }
    if let Some(index) = removed {
        folders.remove(index);
    }
}

/// Lists the chosen drives with the folder on each, and a button removing it.
fn drive_list(ui: &mut egui::Ui, wizard: &mut Wizard, localization: &Localization) {
    let mut removed = None;
    for (index, chosen) in wizard.drives.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.label(localization.text_with(
                "wizard-drive",
                &[("drive", chosen.drive.label.clone().into())],
            ));
            ui.label(localization.text("wizard-drive-subfolder"));
            ui.add(
                egui::TextEdit::singleline(&mut chosen.subfolder)
                    .hint_text(localization.text("wizard-drive-subfolder-hint"))
                    .desired_width(160.0),
            );
            if ui.small_button("×").clicked() {
                removed = Some(index);
            }
        });
    }
    if let Some(index) = removed {
        wizard.drives.remove(index);
    }
}

fn schedule(ui: &mut egui::Ui, wizard: &mut Wizard, localization: &Localization) {
    if !wizard.drives.is_empty() {
        ui.label(localization.text("wizard-when-plugged-in"));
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
        ui.separator();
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
    if wizard.schedule_choice != ScheduleChoice::Manual {
        ui.weak(localization.text("wizard-schedule-explanation"));
    }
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
    let mut name = wizard.name(localization);
    ui.horizontal(|ui| {
        ui.label(localization.text("wizard-name"));
        if ui.text_edit_singleline(&mut name).changed() {
            wizard.set_name(name.clone());
        }
    });
    ui.separator();
    let join = |folders: &[PathBuf]| {
        folders
            .iter()
            .map(|folder| folder.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let when = match wizard.schedule_choice {
        ScheduleChoice::Manual => localization.text("wizard-manual"),
        ScheduleChoice::Daily => {
            localization.text_with("wizard-summary-daily", &[("time", clock(wizard).into())])
        }
        ScheduleChoice::Weekly => {
            let days: Vec<String> = WEEKDAYS
                .iter()
                .filter(|(weekday, _)| wizard.weekdays.contains(weekday))
                .map(|(_, key)| localization.text(key))
                .collect();
            localization.text_with(
                "wizard-summary-weekly",
                &[
                    ("days", days.join(", ").into()),
                    ("time", clock(wizard).into()),
                ],
            )
        }
        ScheduleChoice::EveryNumberOfHours => {
            localization.text_with("wizard-summary-hours", &[("hours", wizard.hours.into())])
        }
    };
    egui::Grid::new("summary").num_columns(2).show(ui, |ui| {
        ui.label(localization.text("wizard-summary-backs-up"));
        ui.label(join(&wizard.source_folders));
        ui.end_row();
        ui.label(localization.text("wizard-summary-to"));
        let drives = wizard.drives.iter().map(|chosen| {
            let drive = ("drive", chosen.drive.label.clone().into());
            match chosen.subfolder() {
                Some(subfolder) => localization.text_with(
                    "wizard-drive-with-subfolder",
                    &[drive, ("subfolder", subfolder.into())],
                ),
                None => localization.text_with("wizard-drive", &[drive]),
            }
        });
        let destinations: Vec<String> = wizard
            .destinations
            .iter()
            .map(|folder| folder.display().to_string())
            .chain(drives)
            .collect();
        ui.label(destinations.join(", "));
        ui.end_row();
        ui.label(localization.text("wizard-summary-when"));
        ui.label(when);
        ui.end_row();
        ui.label(localization.text("wizard-summary-keeps"));
        ui.label(localization.text_with(
            "wizard-summary-versions",
            &[("count", wizard.versions_to_keep.into())],
        ));
        ui.end_row();
    });
}

fn clock(wizard: &Wizard) -> String {
    format!(
        "{:02}:{:02}",
        wizard.time_of_day.hour, wizard.time_of_day.minute
    )
}
