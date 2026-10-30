//! The sidebar: the logo, the sections and how all backups are doing.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Margin, RichText, Sense, Stroke};

use super::{UserAction, language};
use crate::localization::Localization;
use crate::theme;
use crate::view_model::{PlanStatus, Section, ViewModel};

/// Width and height of the logo next to the app's name.
const LOGO_SIZE: f32 = 44.0;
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
        logo(ui);
        ui.label(
            RichText::new("lazymum")
                .font(FontId::new(24.0, theme::bold()))
                .strong(),
        );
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

/// The app's icon next to its name, scaled once to the screen's pixel size and kept in egui's memory.
fn logo(ui: &mut egui::Ui) {
    // Pixels per point is part of the id, so moving to a screen with another scale scales again.
    let pixel_size = (LOGO_SIZE * ui.ctx().pixels_per_point()).round() as u32;
    let id = egui::Id::new(("logo", pixel_size));
    // Loading the texture inside `data` would lock the context twice.
    let stored: Option<egui::TextureHandle> = ui.ctx().data(|data| data.get_temp(id));
    let texture = stored.unwrap_or_else(|| {
        let texture = ui.ctx().load_texture(
            "logo",
            scaled_icon(pixel_size),
            egui::TextureOptions::LINEAR,
        );
        ui.ctx()
            .data_mut(|data| data.insert_temp(id, texture.clone()));
        texture
    });
    ui.add(egui::Image::new(&texture).fit_to_exact_size(egui::vec2(LOGO_SIZE, LOGO_SIZE)));
}

/// The app's icon resized to `pixel_size` on the CPU, since the GPU's plain linear shrinking looks jagged.
fn scaled_icon(pixel_size: u32) -> egui::ColorImage {
    let icon = crate::application_icon();
    let mut full_size = image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba)
        .expect("the icon's pixels match its size");
    // Transparent pixels are black, so without premultiplying they darken the rounded edge.
    for pixel in full_size.pixels_mut() {
        let [red, green, blue, alpha] = pixel.0;
        let premultiply = |channel: u8| (u16::from(channel) * u16::from(alpha) / 255) as u8;
        pixel.0 = [
            premultiply(red),
            premultiply(green),
            premultiply(blue),
            alpha,
        ];
    }
    // Triangle has no negative lobes, so unlike Lanczos it draws no dark halo.
    let scaled = image::imageops::resize(
        &full_size,
        pixel_size,
        pixel_size,
        image::imageops::FilterType::Triangle,
    );
    egui::ColorImage::from_rgba_premultiplied(
        [pixel_size as usize, pixel_size as usize],
        scaled.as_raw(),
    )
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
