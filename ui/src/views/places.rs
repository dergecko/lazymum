//! Every backup place with its plans and free space, and the drives plugged in to use for backups.

use api::views::{
    BackupPlaceOverviewView, ConnectedDriveView, DestinationCapabilitiesView, PlaceKindView,
};
use eframe::egui::{self, RichText};

use super::home::problem_notice;
use super::{FolderKind, UserAction, tiles};
use crate::localization::Localization;
use crate::places::{PlaceEditing, PlacesScreen};
use crate::text::{Describe, size};
use crate::theme;

/// Draws the places screen. Name fields change the screen directly, the rest is returned as actions.
pub(crate) fn show(
    ui: &mut egui::Ui,
    screen: &mut PlacesScreen,
    localization: &Localization,
) -> Vec<UserAction> {
    let mut actions = Vec::new();
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            theme::page_header(
                ui,
                &localization.text("places-heading"),
                &localization.text("places-explanation"),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(theme::primary_button(
                    localization.text("places-add-folder"),
                ))
                .clicked()
            {
                actions.push(UserAction::PickFolder(FolderKind::NewPlace));
            }
        });
    });
    ui.add_space(24.0);
    if screen.editing.is_some() {
        name_card(ui, screen, &mut actions, localization);
        ui.add_space(tiles::CARD_SPACING);
    } else if let Some(rejection) = &screen.rejection {
        if problem_notice(ui, &rejection.describe(localization), localization) {
            screen.rejection = None;
        }
        ui.add_space(tiles::CARD_SPACING);
    }
    let overview = screen.overview().to_vec();
    if overview.is_empty() {
        tiles::full_width_card(ui, |ui| {
            let text = if screen.is_loading() {
                localization.text("places-looking")
            } else {
                localization.text("places-none")
            };
            ui.label(RichText::new(text).color(theme::MUTED_TEXT));
        });
        ui.add_space(tiles::CARD_SPACING);
    }
    tiles::tiles(ui, &overview, |ui, place| {
        show_place(ui, place, screen, &mut actions, localization);
    });
    let new_drives = screen.new_drives();
    if !new_drives.is_empty() {
        ui.add_space(8.0);
        ui.label(
            RichText::new(localization.text("places-new-drives"))
                .size(theme::TITLE_SIZE)
                .strong(),
        );
        ui.label(
            RichText::new(localization.text("places-new-drives-explanation"))
                .color(theme::MUTED_TEXT),
        );
        ui.add_space(8.0);
        tiles::tiles(ui, &new_drives, |ui, drive| {
            show_drive(ui, drive, screen, &mut actions, localization);
        });
    }
    actions
}

/// The name field for a folder being added or a place being renamed, with save and cancel.
fn name_card(
    ui: &mut egui::Ui,
    screen: &mut PlacesScreen,
    actions: &mut Vec<UserAction>,
    localization: &Localization,
) {
    let is_saving = screen.is_saving;
    let rejection = screen.rejection.clone();
    let mut is_cancelled = false;
    tiles::full_width_card(ui, |ui| {
        let Some(editing) = screen.editing.as_mut() else {
            return;
        };
        let title = match editing {
            PlaceEditing::AddFolder { .. } => "places-new-folder",
            PlaceEditing::Rename { .. } => "places-rename",
        };
        ui.label(
            RichText::new(localization.text(title))
                .size(theme::TITLE_SIZE)
                .strong(),
        );
        if let PlaceEditing::AddFolder { path, .. } = editing {
            ui.label(RichText::new(path.display().to_string()).color(theme::MUTED_TEXT));
        }
        ui.label(localization.text("places-name"));
        ui.add(egui::TextEdit::singleline(editing.name_mut()).desired_width(f32::INFINITY));
        if let Some(rejection) = &rejection {
            ui.colored_label(theme::FAILURE, rejection.describe(localization));
        }
        ui.horizontal(|ui| {
            let label = if is_saving {
                localization.text("drives-saving")
            } else {
                localization.text("drives-save")
            };
            if ui
                .add_enabled(!is_saving, theme::primary_button(label))
                .clicked()
            {
                actions.push(UserAction::SavePlaceEdit);
            }
            if ui
                .add(theme::quiet_button(localization.text("button-cancel")))
                .clicked()
            {
                is_cancelled = true;
            }
        });
    });
    if is_cancelled {
        screen.cancel_editing();
    }
}

fn show_place(
    ui: &mut egui::Ui,
    overview: &BackupPlaceOverviewView,
    screen: &mut PlacesScreen,
    actions: &mut Vec<UserAction>,
    localization: &Localization,
) {
    let place = &overview.place;
    let is_folder = matches!(place.kind, PlaceKindView::Folder { .. });
    ui.horizontal(|ui| {
        let color = place_color(overview);
        let icon = if is_folder { "🗀" } else { "🖴" };
        theme::icon_badge(ui, icon, color, tint(color), 48.0, false);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(&place.name).size(18.0).strong());
            let location = match (&overview.location, is_folder) {
                (Some(location), _) => location.display().to_string(),
                (None, true) => localization.text("places-not-available"),
                (None, false) => localization.text("places-not-plugged-in"),
            };
            ui.label(RichText::new(location).size(14.0).color(theme::MUTED_TEXT));
        });
    });
    if let Some(free_space_in_bytes) = overview.free_space_in_bytes {
        theme::chip(
            ui,
            "💾",
            &localization.text_with(
                "places-free-space",
                &[("size", size(free_space_in_bytes, localization).into())],
            ),
            theme::TEXT,
            theme::SUBTLE,
        );
    }
    let used_by = if overview.used_by.is_empty() {
        localization.text("places-unused")
    } else {
        localization.text_with(
            "places-used-by",
            &[("plans", overview.used_by.join(", ").into())],
        )
    };
    ui.label(RichText::new(used_by).size(14.0).color(theme::MUTED_TEXT));
    if overview.location.is_some() {
        for warning in warnings(overview.capabilities, localization) {
            ui.label(
                RichText::new(format!("⚠ {warning}"))
                    .size(14.0)
                    .color(theme::WARNING),
            );
        }
    }
    ui.horizontal_wrapped(|ui| {
        if ui
            .add(theme::quiet_button(format!(
                "✏  {}",
                localization.text("places-rename")
            )))
            .clicked()
        {
            screen.start_renaming(place.id);
        }
        if is_folder
            && ui
                .add(theme::quiet_button(format!(
                    "🗁  {}",
                    localization.text("places-change-folder")
                )))
                .clicked()
        {
            actions.push(UserAction::PickFolder(FolderKind::MovePlace(place.id)));
        }
        let delete = ui
            .add_enabled(
                overview.used_by.is_empty() && !screen.is_saving,
                theme::quiet_button(format!("🗑  {}", localization.text("places-delete"))),
            )
            .on_disabled_hover_text(localization.text("places-delete-used"));
        if delete.clicked() {
            actions.push(UserAction::DeletePlace(place.id));
        }
    });
}

/// Grey while it isn't available, amber with warnings, green for a folder or drive ready to use.
fn place_color(overview: &BackupPlaceOverviewView) -> egui::Color32 {
    match (&overview.location, overview.capabilities) {
        (None, _) => theme::IDLE,
        (Some(_), None) => theme::FAILURE,
        (Some(_), Some(capabilities)) if has_limits(capabilities) => theme::WARNING,
        (Some(_), Some(_)) => theme::SUCCESS,
    }
}

fn has_limits(capabilities: DestinationCapabilitiesView) -> bool {
    !capabilities.supports_hard_links || capabilities.maximum_file_size_in_bytes.is_some()
}

/// A plugged-in drive not used for backups yet, with the field naming it.
fn show_drive(
    ui: &mut egui::Ui,
    drive: &ConnectedDriveView,
    screen: &mut PlacesScreen,
    actions: &mut Vec<UserAction>,
    localization: &Localization,
) {
    ui.horizontal(|ui| {
        let color = status_color(drive);
        theme::icon_badge(ui, "🖴", color, tint(color), 48.0, false);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(&drive.volume_label).size(18.0).strong());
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
    if !is_naming_this {
        if ui
            .add(theme::accent_button(
                localization.text("drives-use-for-backups"),
            ))
            .clicked()
        {
            screen.start_naming(drive.mount_path.clone());
        }
        return;
    }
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
}

/// Green for drives used for backups, amber with warnings, red when lazymum can't write there.
fn status_color(drive: &ConnectedDriveView) -> egui::Color32 {
    match drive.capabilities {
        None => theme::FAILURE,
        Some(capabilities) if has_limits(capabilities) => theme::WARNING,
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
            registered: registered.then(|| api::views::BackupPlaceView {
                id: api::ids::BackupPlaceId(uuid::Uuid::nil()),
                name: "Blue stick".to_string(),
                kind: api::views::PlaceKindView::UsbDrive,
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

    fn place_overview(
        location: Option<&str>,
        capabilities: Option<DestinationCapabilitiesView>,
    ) -> BackupPlaceOverviewView {
        BackupPlaceOverviewView {
            place: api::views::BackupPlaceView {
                id: api::ids::BackupPlaceId(uuid::Uuid::nil()),
                name: "NAS".to_string(),
                kind: PlaceKindView::Folder {
                    path: "/mnt/nas".into(),
                },
            },
            used_by: Vec::new(),
            location: location.map(Into::into),
            free_space_in_bytes: None,
            capabilities,
        }
    }

    #[test_case(place_overview(Some("/mnt/nas"), Some(capabilities(true, None))), theme::SUCCESS ; "ready to use")]
    #[test_case(place_overview(None, None), theme::IDLE ; "not available")]
    #[test_case(place_overview(Some("/mnt/nas"), Some(capabilities(false, None))), theme::WARNING ; "with warnings")]
    #[test_case(place_overview(Some("/mnt/nas"), None), theme::FAILURE ; "not writable")]
    fn should_colour_a_place_by_whether_it_is_ready(
        overview: BackupPlaceOverviewView,
        expected: egui::Color32,
    ) {
        assert_eq!(place_color(&overview), expected);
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
