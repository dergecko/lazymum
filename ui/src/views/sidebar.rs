//! The sidebar: the logo, the sections and how all backups are doing.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Margin, RichText, Sense, Stroke};

use super::{UserAction, language};
use crate::localization::Localization;
use crate::theme;
use crate::view_model::{PlanStatus, Section, ViewModel};

/// Height of a section's button.
const ITEM_HEIGHT: f32 = 44.0;

/// The sections with their icons and the keys of their names.
const SECTIONS: [(Section, &str, &str); 3] = [
    (Section::Plans, "🕓", "sidebar-plans"),
    (Section::BackupPlaces, "🖴", "sidebar-places"),
    (Section::Settings, "⚙", "sidebar-settings"),
];

/// Draws the sidebar and returns what the user did.
pub(crate) fn show(ui: &mut egui::Ui, view_model: &ViewModel) -> Vec<UserAction> {
    let mut actions = Vec::new();
    let localization = &view_model.localization;
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        theme::icon_badge(ui, "♥", theme::SUCCESS, theme::SUCCESS_TINT, 44.0, false);
        ui.label(RichText::new("lazymum").size(24.0).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if language::flag_button(ui, localization) {
                actions.push(UserAction::SwitchLanguage);
            }
        });
    });
    ui.add_space(24.0);
    let current = view_model.section();
    for (section, icon, key) in SECTIONS {
        if section_button(ui, icon, &localization.text(key), section == current) {
            actions.push(UserAction::ShowSection(section));
        }
    }
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
        ui.add_space(8.0);
        status_card(ui, view_model.overall_status(), localization);
    });
    actions
}

/// A full width button with an icon, filled while its section is shown. Returns whether it was clicked.
fn section_button(ui: &mut egui::Ui, icon: &str, text: &str, is_current: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), ITEM_HEIGHT),
        Sense::click(),
    );
    let (fill, icon_color, text_color) = if is_current {
        (theme::ACCENT_TINT, theme::ACCENT, theme::ACCENT_TEXT)
    } else if response.hovered() {
        (theme::BACKGROUND, theme::FAINT_TEXT, theme::TEXT)
    } else {
        (Color32::TRANSPARENT, theme::FAINT_TEXT, theme::MUTED_TEXT)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(theme::WIDGET_CORNER_RADIUS), fill);
    let icon_center = egui::pos2(rect.left() + 28.0, rect.center().y);
    painter.text(
        icon_center,
        Align2::CENTER_CENTER,
        icon,
        FontId::proportional(18.0),
        icon_color,
    );
    painter.text(
        egui::pos2(rect.left() + 52.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(16.0),
        text_color,
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// How all backups are doing, in a sentence the user can trust at a glance.
fn status_card(ui: &mut egui::Ui, status: Option<PlanStatus>, localization: &Localization) {
    let (icon, color, title, explanation) = match status {
        None => (
            "🛡",
            theme::IDLE,
            "sidebar-status-no-plans",
            "sidebar-status-no-plans-explanation",
        ),
        Some(PlanStatus::BackedUp) => (
            "🛡",
            theme::SUCCESS,
            "sidebar-status-backed-up",
            "sidebar-status-backed-up-explanation",
        ),
        Some(PlanStatus::Running) => (
            "⟲",
            theme::ACCENT,
            "sidebar-status-running",
            "sidebar-status-running-explanation",
        ),
        Some(PlanStatus::NotBackedUpYet) => (
            "🕓",
            theme::IDLE,
            "sidebar-status-not-backed-up-yet",
            "sidebar-status-not-backed-up-yet-explanation",
        ),
        Some(PlanStatus::NeedsAttention) => (
            "⚠",
            theme::WARNING,
            "sidebar-status-needs-attention",
            "sidebar-status-needs-attention-explanation",
        ),
        Some(PlanStatus::Failed) => (
            "⚠",
            theme::FAILURE,
            "sidebar-status-failed",
            "sidebar-status-failed-explanation",
        ),
    };
    egui::Frame::new()
        .fill(theme::BACKGROUND)
        .stroke(Stroke::new(1.0, theme::FAINT_BORDER))
        .corner_radius(CornerRadius::same(theme::WIDGET_CORNER_RADIUS))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.label(RichText::new(icon).size(20.0).color(color));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(RichText::new(localization.text(title)).size(14.0).strong());
                    ui.label(
                        RichText::new(localization.text(explanation))
                            .size(12.0)
                            .color(theme::MUTED_TEXT),
                    );
                });
            });
        });
}
