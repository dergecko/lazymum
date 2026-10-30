//! The window's look: warm cream and apricot, soft coral for actions and mocha text.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, Response, RichText, Sense, Shadow,
    Stroke, TextStyle, Theme, Visuals, vec2,
};

/// Behind the cards and the faint blocks inside them.
pub(crate) const BACKGROUND: Color32 = Color32::from_rgb(254, 250, 246);
/// Behind the sidebar.
pub(crate) const SIDEBAR: Color32 = Color32::from_rgb(255, 237, 223);
/// The sidebar's button of the section shown.
pub(crate) const SIDEBAR_SELECTED: Color32 = Color32::from_rgb(255, 216, 194);
/// Cards.
pub(crate) const SURFACE: Color32 = Color32::WHITE;
/// Chips and quiet fills.
pub(crate) const SUBTLE: Color32 = Color32::from_rgb(252, 242, 234);
/// Lines around cards and fields.
pub(crate) const BORDER: Color32 = Color32::from_rgb(240, 228, 218);
/// Lines around buttons and fields, dark enough to show they can be used.
const CONTROL_BORDER: Color32 = Color32::from_rgb(224, 207, 193);
/// Lines around blocks inside cards.
pub(crate) const FAINT_BORDER: Color32 = Color32::from_rgb(246, 238, 230);
/// Behind a button while it is pressed.
const PRESSED_FILL: Color32 = Color32::from_rgb(248, 236, 226);
/// Normal text, a dark mocha that is softer than black.
pub(crate) const TEXT: Color32 = Color32::from_rgb(74, 63, 53);
/// Explanations below headings.
pub(crate) const MUTED_TEXT: Color32 = Color32::from_rgb(150, 134, 119);
/// Labels and icons that stay in the background.
pub(crate) const FAINT_TEXT: Color32 = Color32::from_rgb(190, 176, 163);

/// The main action of a screen, like creating a plan.
pub(crate) const PRIMARY: Color32 = Color32::from_rgb(255, 140, 115);
/// The main action while pointed at.
const PRIMARY_HOVERED: Color32 = Color32::from_rgb(242, 118, 92);
/// Starting backups, the chosen section and running backups.
pub(crate) const ACCENT: Color32 = PRIMARY;
/// Dark accent for text on the accent tint.
pub(crate) const ACCENT_TEXT: Color32 = Color32::from_rgb(196, 88, 62);
/// Light background of accent elements.
pub(crate) const ACCENT_TINT: Color32 = Color32::from_rgb(255, 240, 234);
/// Border of accent elements.
pub(crate) const ACCENT_BORDER: Color32 = Color32::from_rgb(255, 222, 208);

/// Backed up without problems, in the bear's warm caramel.
pub(crate) const SUCCESS: Color32 = Color32::from_rgb(176, 122, 78);
/// Dark caramel for text on the success tint.
pub(crate) const SUCCESS_TEXT: Color32 = Color32::from_rgb(138, 92, 56);
/// Light background of success elements.
pub(crate) const SUCCESS_TINT: Color32 = Color32::from_rgb(248, 234, 218);
/// Partly backed up, stopped or skipped, in a soft honey.
pub(crate) const WARNING: Color32 = Color32::from_rgb(222, 150, 64);
/// Dark honey for text about warnings.
pub(crate) const WARNING_TEXT: Color32 = Color32::from_rgb(150, 96, 36);
/// Light background of warnings.
pub(crate) const WARNING_TINT: Color32 = Color32::from_rgb(255, 242, 224);
/// Failed, in a warm terracotta.
pub(crate) const FAILURE: Color32 = Color32::from_rgb(204, 96, 84);
/// Dark terracotta for text about failures.
pub(crate) const FAILURE_TEXT: Color32 = Color32::from_rgb(158, 64, 54);
/// Light background of failures.
pub(crate) const FAILURE_TINT: Color32 = Color32::from_rgb(252, 234, 229);
/// Not backed up yet.
pub(crate) const IDLE: Color32 = FAINT_TEXT;

/// The light background that goes with a status colour.
pub(crate) fn tint(color: Color32) -> Color32 {
    match color {
        FAILURE => FAILURE_TINT,
        WARNING => WARNING_TINT,
        SUCCESS => SUCCESS_TINT,
        _ => ACCENT_TINT,
    }
}

/// The darker shade of a status colour, readable as text on its tint.
pub(crate) fn text_shade(color: Color32) -> Color32 {
    match color {
        FAILURE => FAILURE_TEXT,
        WARNING => WARNING_TEXT,
        SUCCESS => SUCCESS_TEXT,
        _ => ACCENT_TEXT,
    }
}

/// Rounding of cards.
pub(crate) const CARD_CORNER_RADIUS: u8 = 16;
/// Rounding of buttons, fields and blocks inside cards.
pub(crate) const WIDGET_CORNER_RADIUS: u8 = 12;
/// Rounding that makes the main buttons pills.
const PILL_CORNER_RADIUS: u8 = u8::MAX;
/// Size of page headings.
const PAGE_HEADING_SIZE: f32 = 30.0;
/// Size of card titles and form questions.
pub(crate) const TITLE_SIZE: f32 = 20.0;

/// Font family of page headings and the app's name.
pub(crate) fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// Puts the rounded Nunito in front of egui's fonts, which still draw the symbols.
fn fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "Nunito".into(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/Nunito-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "Nunito Bold".into(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/Nunito-Bold.ttf"
        ))),
    );
    let fallbacks = fonts.families[&FontFamily::Proportional].clone();
    let with_fallbacks = |name: &str| {
        std::iter::once(name.to_owned())
            .chain(fallbacks.iter().cloned())
            .collect()
    };
    fonts
        .families
        .insert(FontFamily::Proportional, with_fallbacks("Nunito"));
    fonts.families.insert(bold(), with_fallbacks("Nunito Bold"));
    fonts
}

/// Sets the light theme with larger text and widgets.
pub(crate) fn apply(context: &egui::Context) {
    context.set_fonts(fonts());
    context.set_theme(Theme::Light);
    context.set_visuals_of(Theme::Light, visuals());
    context.style_mut_of(Theme::Light, |style| {
        style.text_styles = [
            (
                TextStyle::Small,
                FontId::new(13.0, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(16.0, FontFamily::Proportional)),
            (
                TextStyle::Monospace,
                FontId::new(15.0, FontFamily::Monospace),
            ),
            (
                TextStyle::Button,
                FontId::new(16.0, FontFamily::Proportional),
            ),
            (TextStyle::Heading, FontId::new(PAGE_HEADING_SIZE, bold())),
        ]
        .into();
        style.spacing.item_spacing = vec2(10.0, 10.0);
        style.spacing.button_padding = vec2(16.0, 9.0);
        style.spacing.interact_size = vec2(40.0, 36.0);
        style.spacing.text_edit_width = 280.0;
    });
}

fn visuals() -> Visuals {
    let mut visuals = Visuals::light();
    visuals.panel_fill = BACKGROUND;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = SURFACE;
    visuals.faint_bg_color = BACKGROUND;
    visuals.override_text_color = Some(TEXT);
    visuals.weak_text_color = Some(MUTED_TEXT);
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = WARNING_TEXT;
    visuals.error_fg_color = FAILURE_TEXT;
    visuals.selection.bg_fill = ACCENT_BORDER;
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.window_corner_radius = CornerRadius::same(WIDGET_CORNER_RADIUS);
    visuals.menu_corner_radius = CornerRadius::same(WIDGET_CORNER_RADIUS);
    let radius = CornerRadius::same(WIDGET_CORNER_RADIUS);
    let widgets = &mut visuals.widgets;
    for widget in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        widget.corner_radius = radius;
        widget.expansion = 0.0;
    }
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    widgets.inactive.weak_bg_fill = SURFACE;
    widgets.inactive.bg_fill = SURFACE;
    widgets.inactive.bg_stroke = Stroke::new(1.0, CONTROL_BORDER);
    widgets.hovered.weak_bg_fill = SUBTLE;
    widgets.hovered.bg_fill = SUBTLE;
    widgets.hovered.bg_stroke = Stroke::new(1.0, FAINT_TEXT);
    widgets.active.weak_bg_fill = PRESSED_FILL;
    widgets.active.bg_fill = PRESSED_FILL;
    widgets.active.bg_stroke = Stroke::new(1.0, FAINT_TEXT);
    widgets.open.weak_bg_fill = SUBTLE;
    visuals
}

/// The main action of a screen, a white on coral pill.
pub(crate) fn primary_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
        .fill(PRIMARY)
        .stroke(Stroke::new(1.0, PRIMARY_HOVERED))
        .corner_radius(CornerRadius::same(PILL_CORNER_RADIUS))
}

/// Adds the main action of a screen with a soft coral glow below it.
pub(crate) fn add_primary_button(ui: &mut egui::Ui, text: impl Into<String>) -> Response {
    add_raised(ui, primary_button(text), PRIMARY.gamma_multiply(0.35))
}

/// Adds an action next to the main one as a white pill with a soft shadow, like setting up from a backup.
pub(crate) fn add_secondary_button(ui: &mut egui::Ui, text: impl Into<String>) -> Response {
    let button = quiet_button(text)
        .fill(SURFACE)
        .corner_radius(CornerRadius::same(PILL_CORNER_RADIUS));
    add_raised(
        ui,
        button,
        Color32::from_rgba_unmultiplied(150, 110, 80, 40),
    )
}

/// Adds a pill `button` with a shadow of `color` below it, a little stronger while pointed at.
fn add_raised(ui: &mut egui::Ui, button: egui::Button<'_>, color: Color32) -> Response {
    // The shadow's place is taken first, so it is drawn behind the button.
    let shadow = ui.painter().add(egui::Shape::Noop);
    let response = ui.add(button);
    let strength = if response.hovered() { 1.5 } else { 1.0 };
    let shape = Shadow {
        offset: [0, 4],
        blur: 14,
        spread: 0,
        color: color.gamma_multiply(strength),
    }
    .as_shape(response.rect, CornerRadius::same(PILL_CORNER_RADIUS));
    ui.painter().set(shadow, shape);
    response
}

/// An action that destroys something, white on red.
pub(crate) fn danger_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
        .fill(FAILURE)
        .stroke(Stroke::new(1.0, FAILURE))
}

/// A friendly secondary action in light coral, like starting a backup.
pub(crate) fn accent_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).color(ACCENT_TEXT).strong())
        .fill(ACCENT_TINT)
        .stroke(Stroke::new(1.0, ACCENT_BORDER))
        .corner_radius(CornerRadius::same(PILL_CORNER_RADIUS))
}

/// A secondary action in muted text, like Cancel.
pub(crate) fn quiet_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).color(MUTED_TEXT))
}

/// The page's heading with a line explaining it.
pub(crate) fn page_header(ui: &mut egui::Ui, title: &str, explanation: &str) {
    ui.heading(RichText::new(title).strong());
    ui.label(RichText::new(explanation).color(MUTED_TEXT));
}

/// A link back to where the user came from. Returns whether it was clicked.
pub(crate) fn back_link(ui: &mut egui::Ui, text: &str) -> bool {
    ui.add(quiet_button(format!("⬅  {text}"))).clicked()
}

/// A small upper case label above a block, like `LATEST BACKUP`.
pub(crate) fn caption(text: &str) -> RichText {
    RichText::new(text.to_uppercase())
        .size(12.0)
        .strong()
        .color(FAINT_TEXT)
        .extra_letter_spacing(0.8)
}

/// A rounded tag with an icon, like the schedule of a plan.
pub(crate) fn chip(ui: &mut egui::Ui, icon: &str, text: &str, color: Color32, fill: Color32) {
    egui::Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon).size(13.0).color(color));
                ui.label(RichText::new(text).size(14.0).color(color));
            });
        });
}

/// An icon on a coloured background, round or as a rounded square.
pub(crate) fn icon_badge(
    ui: &mut egui::Ui,
    icon: &str,
    color: Color32,
    fill: Color32,
    size: f32,
    is_round: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let radius = if is_round {
        CornerRadius::same(u8::MAX)
    } else {
        CornerRadius::same(WIDGET_CORNER_RADIUS)
    };
    ui.painter().rect_filled(rect, radius, fill);
    let galley =
        ui.painter()
            .layout_no_wrap(icon.to_owned(), FontId::new(size * 0.5, bold()), color);
    // Symbols from the fallback fonts sit high or low in their line, so the drawn shape is centred instead.
    let origin = rect.center() - galley.mesh_bounds.center().to_vec2();
    ui.painter().galley(origin, galley, color);
    response
}

/// A tinted block with an icon and a message, for explanations and problems.
pub(crate) fn notice<R>(
    ui: &mut egui::Ui,
    icon: &str,
    color: Color32,
    fill: Color32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.15)))
        .corner_radius(CornerRadius::same(WIDGET_CORNER_RADIUS))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.label(RichText::new(icon).color(color).size(18.0));
                ui.vertical(|ui| {
                    ui.visuals_mut().override_text_color = Some(color);
                    add_contents(ui)
                })
                .inner
            })
            .inner
        })
        .inner
}

/// A faint block inside a card, for grouping like the latest results.
pub(crate) fn inset<R>(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(BACKGROUND)
        .stroke(Stroke::new(1.0, FAINT_BORDER))
        .corner_radius(CornerRadius::same(WIDGET_CORNER_RADIUS))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui)
        })
        .inner
}
