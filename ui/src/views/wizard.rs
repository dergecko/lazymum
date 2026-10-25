//! The new-plan wizard, one screen per step.

use std::path::PathBuf;

use api::views::{UsbTriggerModeView, WeekdayView};
use eframe::egui::{self, DragValue, RichText};

use super::{FolderKind, UserAction};
use crate::localization::Localization;
use crate::text::Describe;
use crate::wizard::{MAXIMUM_VERSIONS_TO_KEEP, ScheduleChoice, Wizard, WizardStep};

const WEEKDAYS: [(WeekdayView, &str); 7] = [
    (WeekdayView::Monday, "Mo"),
    (WeekdayView::Tuesday, "Tu"),
    (WeekdayView::Wednesday, "We"),
    (WeekdayView::Thursday, "Th"),
    (WeekdayView::Friday, "Fr"),
    (WeekdayView::Saturday, "Sa"),
    (WeekdayView::Sunday, "Su"),
];

/// Draws the current step. Form fields change the wizard directly, the rest is returned as actions.
pub(crate) fn show(
    ui: &mut egui::Ui,
    wizard: &mut Wizard,
    localization: &Localization,
) -> Vec<UserAction> {
    let mut actions = Vec::new();
    ui.heading("New backup plan");
    let (number, title) = match wizard.step {
        WizardStep::SourceFolders => (1, "What should be backed up?"),
        WizardStep::Destinations => (2, "Where should the backup go?"),
        WizardStep::Schedule => (3, "When should it run?"),
        WizardStep::VersionsToKeep => (4, "How many versions should be kept?"),
        WizardStep::Summary => (5, "Name and check"),
    };
    ui.label(RichText::new(format!("Step {number} of 5 · {title}")).strong());
    ui.add_space(8.0);

    match wizard.step {
        WizardStep::SourceFolders => {
            folder_list(ui, &mut wizard.source_folders);
            if ui.button("+ Add folder…").clicked() {
                actions.push(UserAction::PickFolder(FolderKind::SourceFolder));
            }
        }
        WizardStep::Destinations => {
            folder_list(ui, &mut wizard.destinations);
            drive_list(ui, wizard);
            ui.horizontal(|ui| {
                if ui.button("+ Add folder…").clicked() {
                    actions.push(UserAction::PickFolder(FolderKind::Destination));
                }
                let drives_to_add = wizard.drives_to_add();
                ui.add_enabled_ui(!drives_to_add.is_empty(), |ui| {
                    ui.menu_button("+ Add drive", |ui| {
                        for drive in drives_to_add {
                            if ui.button(&drive.label).clicked() {
                                wizard.add_drive(drive);
                                ui.close();
                            }
                        }
                    });
                });
            });
            ui.label("A folder, a mounted network share, or a USB drive set up under \"Drives\".");
        }
        WizardStep::Schedule => schedule(ui, wizard),
        WizardStep::VersionsToKeep => {
            ui.horizontal(|ui| {
                ui.label("Keep the last");
                ui.add(
                    DragValue::new(&mut wizard.versions_to_keep)
                        .range(1..=MAXIMUM_VERSIONS_TO_KEEP),
                );
                ui.label("backups");
            });
            ui.label("Older ones are deleted automatically. Files that didn't change take no extra space.");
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
        if wizard.step != WizardStep::SourceFolders && ui.button("Back").clicked() {
            wizard.back();
        }
        if ui.button("Cancel").clicked() {
            actions.push(UserAction::CloseWizard);
        }
        let can_go_next = wizard.can_go_next();
        if wizard.step == WizardStep::Summary {
            let label = if wizard.is_creating {
                "Creating…"
            } else {
                "Create plan"
            };
            if ui
                .add_enabled(can_go_next, egui::Button::new(label))
                .clicked()
            {
                actions.push(UserAction::CreatePlan);
            }
        } else if ui
            .add_enabled(can_go_next, egui::Button::new("Next"))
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

/// Lists the chosen drives, each with a button removing it.
fn drive_list(ui: &mut egui::Ui, wizard: &mut Wizard) {
    let mut removed = None;
    for (index, drive) in wizard.drives.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(format!("{} (USB drive)", drive.label));
            if ui.small_button("×").clicked() {
                removed = Some(index);
            }
        });
    }
    if let Some(index) = removed {
        wizard.drives.remove(index);
    }
}

fn schedule(ui: &mut egui::Ui, wizard: &mut Wizard) {
    if !wizard.drives.is_empty() {
        ui.label("When the drive is plugged in:");
        ui.horizontal(|ui| {
            ui.radio_value(
                &mut wizard.usb_trigger_mode,
                UsbTriggerModeView::StartAtOnce,
                "Start the backup",
            );
            ui.radio_value(
                &mut wizard.usb_trigger_mode,
                UsbTriggerModeView::AskFirst,
                "Ask me first",
            );
        });
        ui.separator();
    }
    ui.radio_value(
        &mut wizard.schedule_choice,
        ScheduleChoice::Manual,
        "Only when I click \"Backup Now\"",
    );
    ui.horizontal(|ui| {
        ui.radio_value(
            &mut wizard.schedule_choice,
            ScheduleChoice::Daily,
            "Every day at",
        );
        if wizard.schedule_choice == ScheduleChoice::Daily {
            time_of_day(ui, wizard);
        }
    });
    ui.horizontal(|ui| {
        ui.radio_value(
            &mut wizard.schedule_choice,
            ScheduleChoice::Weekly,
            "On these days:",
        );
        if wizard.schedule_choice == ScheduleChoice::Weekly {
            for (weekday, label) in WEEKDAYS {
                let mut is_chosen = wizard.weekdays.contains(&weekday);
                if ui.toggle_value(&mut is_chosen, label).changed() {
                    if is_chosen {
                        wizard.weekdays.push(weekday);
                    } else {
                        wizard.weekdays.retain(|chosen| *chosen != weekday);
                    }
                }
            }
            ui.label("at");
            time_of_day(ui, wizard);
        }
    });
    ui.horizontal(|ui| {
        ui.radio_value(
            &mut wizard.schedule_choice,
            ScheduleChoice::EveryNumberOfHours,
            "Every",
        );
        ui.add_enabled(
            wizard.schedule_choice == ScheduleChoice::EveryNumberOfHours,
            DragValue::new(&mut wizard.hours).range(1..=24),
        );
        ui.label("hours");
    });
    if wizard.schedule_choice != ScheduleChoice::Manual {
        ui.weak(
            "Runs while lazymum is open. A backup missed while it was closed runs when it starts.",
        );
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
        ui.label("Name:");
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
        ScheduleChoice::Manual => "Only when I click \"Backup Now\"".to_string(),
        ScheduleChoice::Daily => format!("Every day at {}", clock(wizard)),
        ScheduleChoice::Weekly => {
            let days: Vec<&str> = WEEKDAYS
                .iter()
                .filter(|(weekday, _)| wizard.weekdays.contains(weekday))
                .map(|(_, label)| *label)
                .collect();
            format!("{} at {}", days.join(", "), clock(wizard))
        }
        ScheduleChoice::EveryNumberOfHours => format!("Every {} hours", wizard.hours),
    };
    egui::Grid::new("summary").num_columns(2).show(ui, |ui| {
        ui.label("Backs up");
        ui.label(join(&wizard.source_folders));
        ui.end_row();
        ui.label("To");
        let drives = wizard
            .drives
            .iter()
            .map(|drive| format!("{} (USB drive)", drive.label));
        let destinations: Vec<String> = wizard
            .destinations
            .iter()
            .map(|folder| folder.display().to_string())
            .chain(drives)
            .collect();
        ui.label(destinations.join(", "));
        ui.end_row();
        ui.label("When");
        ui.label(when);
        ui.end_row();
        ui.label("Keeps");
        ui.label(format!("the last {} backups", wizard.versions_to_keep));
        ui.end_row();
    });
}

fn clock(wizard: &Wizard) -> String {
    format!(
        "{:02}:{:02}",
        wizard.time_of_day.hour, wizard.time_of_day.minute
    )
}
