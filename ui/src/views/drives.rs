//! The drives plugged in right now, with registering one for backups.

use api::views::{ConnectedDriveView, DestinationCapabilitiesView};
use eframe::egui::{self, RichText};

use super::{UserAction, tiles};
use crate::drives::DrivesScreen;
use crate::localization::Localization;
use crate::text::{Describe, size};
use crate::theme;

/// Draws the drives screen. The name field changes the screen directly, the rest is returned as actions.
pub(crate) fn show(
    ui: &mut egui::Ui,
    screen: &mut DrivesScreen,
    localization: &Localization,
) -> Vec<UserAction> {
    let mut actions = Vec::new();
    theme::page_header(
        ui,
        &localization.text("drives-heading"),
        &localization.text("drives-explanation"),
    );
    ui.add_space(24.0);
    if screen.connected().is_empty() {
        tiles::full_width_card(ui, |ui| {
            let text = if screen.is_loading() {
                localization.text("drives-looking")
            } else {
                localization.text("drives-none")
            };
            ui.label(RichText::new(text).color(theme::MUTED_TEXT));
        });
    }
    let drives = screen.connected().to_vec();
    tiles::tiles(ui, &drives, |ui, drive| {
        show_drive(ui, drive, screen, &mut actions, localization);
    });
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
        let color = status_color(drive);
        theme::icon_badge(ui, "🖴", color, tint(color), 48.0, false);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(name).size(18.0).strong());
            ui.label(
                RichText::new(drive.mount_path.display().to_string())
                    .size(14.0)
                    .color(theme::MUTED_TEXT),
            );
        });
    });
    for warning in warnings(drive.capabilities, localization) {
        ui.label(
            RichText::new(format!("⚠ {warning}"))
                .size(14.0)
                .color(theme::WARNING),
        );
    }

    let is_naming_this = screen
        .naming
        .as_ref()
        .is_some_and(|naming| naming.mount_path == drive.mount_path);
    if is_naming_this {
        if let Some(naming) = screen.naming.as_mut() {
            ui.label(localization.text("drives-name"));
            ui.add(egui::TextEdit::singleline(&mut naming.label).desired_width(f32::INFINITY));
        }
        if let Some(rejection) = &screen.rejection {
            ui.colored_label(theme::FAILURE, rejection.describe(localization));
        }
        ui.horizontal(|ui| {
            let label = if screen.is_registering {
                localization.text("drives-saving")
            } else {
                localization.text("drives-save")
            };
            if ui
                .add_enabled(!screen.is_registering, theme::primary_button(label))
                .clicked()
            {
                actions.push(UserAction::RegisterDrive);
            }
            if ui
                .add(theme::quiet_button(localization.text("button-cancel")))
                .clicked()
            {
                screen.cancel_naming();
            }
        });
        return;
    }
    let button = if drive.registered.is_some() {
        ui.horizontal(|ui| {
            theme::chip(
                ui,
                "✔",
                &localization.text("drives-used-for-backups"),
                theme::SUCCESS_TEXT,
                theme::SUCCESS_TINT,
            );
            ui.add(theme::quiet_button(localization.text("drives-rename")))
        })
        .inner
    } else {
        ui.add(theme::accent_button(
            localization.text("drives-use-for-backups"),
        ))
    };
    if button.clicked() {
        screen.start_naming(drive.mount_path.clone());
    }
}

/// Green for drives used for backups, amber with warnings, red when lazymum can't write there.
fn status_color(drive: &ConnectedDriveView) -> egui::Color32 {
    match drive.capabilities {
        None => theme::FAILURE,
        Some(capabilities)
            if !capabilities.supports_hard_links
                || capabilities.maximum_file_size_in_bytes.is_some() =>
        {
            theme::WARNING
        }
        Some(_) if drive.registered.is_some() => theme::SUCCESS,
        Some(_) => theme::ACCENT,
    }
}

/// The light background that goes with a status colour.
fn tint(color: egui::Color32) -> egui::Color32 {
    match color {
        theme::FAILURE => theme::FAILURE_TINT,
        theme::WARNING => theme::WARNING_TINT,
        theme::SUCCESS => theme::SUCCESS_TINT,
        _ => theme::ACCENT_TINT,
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

    fn drive(
        registered: bool,
        capabilities: Option<DestinationCapabilitiesView>,
    ) -> ConnectedDriveView {
        ConnectedDriveView {
            mount_path: "/media/stick".into(),
            volume_label: "STICK".to_string(),
            registered: registered.then(|| api::views::UsbDeviceView {
                id: api::ids::DeviceId(uuid::Uuid::nil()),
                label: "Blue stick".to_string(),
            }),
            capabilities,
        }
    }

    #[test_case(drive(true, Some(capabilities(true, None))), theme::SUCCESS ; "used for backups")]
    #[test_case(drive(false, Some(capabilities(true, None))), theme::ACCENT ; "not used yet")]
    #[test_case(drive(true, Some(capabilities(false, None))), theme::WARNING ; "with warnings")]
    #[test_case(drive(false, None), theme::FAILURE ; "not writable")]
    fn should_colour_a_drive_by_what_it_can_do(drive: ConnectedDriveView, expected: egui::Color32) {
        assert_eq!(status_color(&drive), expected);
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
