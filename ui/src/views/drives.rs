//! The drives plugged in right now, with registering one for backups.

use api::views::{ConnectedDriveView, DestinationCapabilitiesView};
use eframe::egui::{self, RichText};

use super::UserAction;
use crate::drives::DrivesScreen;
use crate::localization::Localization;
use crate::text::{Describe, size};

/// Draws the drives screen. The name field changes the screen directly, the rest is returned as actions.
pub(crate) fn show(
    ui: &mut egui::Ui,
    screen: &mut DrivesScreen,
    localization: &Localization,
) -> Vec<UserAction> {
    let mut actions = Vec::new();
    ui.horizontal(|ui| {
        ui.heading(localization.text("drives-heading"));
        if ui.button(localization.text("button-close")).clicked() {
            actions.push(UserAction::CloseDrives);
        }
    });
    ui.label(localization.text("drives-explanation"));
    ui.add_space(8.0);
    if screen.connected().is_empty() {
        ui.label(if screen.is_loading() {
            localization.text("drives-looking")
        } else {
            localization.text("drives-none")
        });
    }
    let drives = screen.connected().to_vec();
    for drive in &drives {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            show_drive(ui, drive, screen, &mut actions, localization);
        });
        ui.add_space(4.0);
    }
    actions
}

fn show_drive(
    ui: &mut egui::Ui,
    drive: &ConnectedDriveView,
    screen: &mut DrivesScreen,
    actions: &mut Vec<UserAction>,
    localization: &Localization,
) {
    let name = drive
        .registered
        .as_ref()
        .map_or(drive.volume_label.as_str(), |device| device.label.as_str());
    ui.horizontal(|ui| {
        ui.label(RichText::new(name).strong());
        ui.weak(drive.mount_path.display().to_string());
    });
    for warning in warnings(drive.capabilities, localization) {
        ui.colored_label(ui.visuals().warn_fg_color, warning);
    }

    let is_naming_this = screen
        .naming
        .as_ref()
        .is_some_and(|naming| naming.mount_path == drive.mount_path);
    if is_naming_this {
        if let Some(naming) = screen.naming.as_mut() {
            ui.horizontal(|ui| {
                ui.label(localization.text("drives-name"));
                ui.text_edit_singleline(&mut naming.label);
            });
        }
        if let Some(rejection) = &screen.rejection {
            ui.colored_label(
                ui.visuals().error_fg_color,
                rejection.describe(localization),
            );
        }
        ui.horizontal(|ui| {
            let label = if screen.is_registering {
                localization.text("drives-saving")
            } else {
                localization.text("drives-save")
            };
            if ui
                .add_enabled(!screen.is_registering, egui::Button::new(label))
                .clicked()
            {
                actions.push(UserAction::RegisterDrive);
            }
            if ui.button(localization.text("button-cancel")).clicked() {
                screen.cancel_naming();
            }
        });
        return;
    }
    let button = if drive.registered.is_some() {
        ui.horizontal(|ui| {
            ui.label(localization.text("drives-used-for-backups"));
            ui.small_button(localization.text("drives-rename"))
        })
        .inner
    } else {
        ui.button(localization.text("drives-use-for-backups"))
    };
    if button.clicked() {
        screen.start_naming(drive.mount_path.clone());
    }
}

/// What the user should know before backing up to the drive.
fn warnings(
    capabilities: Option<DestinationCapabilitiesView>,
    localization: &Localization,
) -> Vec<String> {
    let Some(capabilities) = capabilities else {
        return vec![localization.text("drives-not-writable")];
    };
    let mut warnings = Vec::new();
    if !capabilities.supports_hard_links {
        warnings.push(localization.text("drives-full-copies"));
    }
    if let Some(maximum) = capabilities.maximum_file_size_in_bytes {
        warnings.push(localization.text_with(
            "drives-file-size-limit",
            &[("maximum", size(maximum, localization).into())],
        ));
    }
    warnings
}

#[cfg(test)]
mod tests {
    use test_case::test_case;

    use super::*;

    fn capabilities(
        supports_hard_links: bool,
        maximum: Option<u64>,
    ) -> DestinationCapabilitiesView {
        DestinationCapabilitiesView {
            supports_hard_links,
            supports_symbolic_links: supports_hard_links,
            maximum_file_size_in_bytes: maximum,
        }
    }

    #[test_case(Some(capabilities(true, None)), &[] ; "a drive that can store everything")]
    #[test_case(Some(capabilities(false, None)), &["Each version is a full copy, so this drive fills up faster."] ; "exfat")]
    #[test_case(Some(capabilities(false, Some(4_294_967_295))), &["Each version is a full copy, so this drive fills up faster.", "Files over 4.3 GB can't be stored."] ; "fat32")]
    #[test_case(None, &["lazymum can't write to this drive."] ; "a read only drive")]
    fn should_warn_about_what_a_drive_can_not_store(
        capabilities: Option<DestinationCapabilitiesView>,
        expected: &[&str],
    ) {
        assert_eq!(warnings(capabilities, &Localization::default()), expected);
    }
}
