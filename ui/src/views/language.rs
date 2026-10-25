//! The flag that shows the window's language and switches to the other one.

use api::views::LanguageView;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2, pos2, vec2};

use crate::localization::Localization;

/// Size of the flag, 3 by 2 like most flags.
const FLAG_SIZE: Vec2 = vec2(24.0, 16.0);

/// Draws the flag of the current language. Returns whether it was clicked.
pub(crate) fn flag_button(ui: &mut egui::Ui, localization: &Localization) -> bool {
    let (rect, response) = ui.allocate_exact_size(FLAG_SIZE, Sense::click());
    let painter = ui.painter_at(rect);
    match localization.language() {
        LanguageView::English => paint_union_flag(&painter, rect),
        LanguageView::German => paint_german_flag(&painter, rect),
    }
    let border = if response.hovered() {
        ui.visuals().widgets.hovered.fg_stroke
    } else {
        Stroke::new(1.0, ui.visuals().weak_text_color())
    };
    painter.rect_stroke(rect, 0.0, border, egui::StrokeKind::Inside);
    response
        .on_hover_text(localization.text("language-switch"))
        .clicked()
}

/// The other language, which a click on the flag switches to.
pub(crate) fn other_language(language: LanguageView) -> LanguageView {
    match language {
        LanguageView::English => LanguageView::German,
        LanguageView::German => LanguageView::English,
    }
}

fn paint_german_flag(painter: &egui::Painter, rect: Rect) {
    let stripe_height = rect.height() / 3.0;
    let colors = [
        Color32::from_rgb(0, 0, 0),
        Color32::from_rgb(221, 0, 0),
        Color32::from_rgb(255, 206, 0),
    ];
    for (index, color) in colors.into_iter().enumerate() {
        let top = rect.top() + stripe_height * index as f32;
        let stripe = Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), stripe_height));
        painter.rect_filled(stripe, 0.0, color);
    }
}

/// A simplified Union Flag: blue field, white and red diagonals, white and red cross.
fn paint_union_flag(painter: &egui::Painter, rect: Rect) {
    let blue = Color32::from_rgb(1, 33, 105);
    let red = Color32::from_rgb(200, 16, 46);
    let unit = rect.height() / 30.0;
    painter.rect_filled(rect, 0.0, blue);
    let diagonals: [[Pos2; 2]; 2] = [
        [rect.left_top(), rect.right_bottom()],
        [rect.left_bottom(), rect.right_top()],
    ];
    for diagonal in diagonals {
        painter.line_segment(diagonal, Stroke::new(6.0 * unit, Color32::WHITE));
        painter.line_segment(diagonal, Stroke::new(2.0 * unit, red));
    }
    let center = rect.center();
    let horizontal = [pos2(rect.left(), center.y), pos2(rect.right(), center.y)];
    let vertical = [pos2(center.x, rect.top()), pos2(center.x, rect.bottom())];
    for line in [horizontal, vertical] {
        painter.line_segment(line, Stroke::new(10.0 * unit, Color32::WHITE));
        painter.line_segment(line, Stroke::new(6.0 * unit, red));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_switch_between_english_and_german() {
        assert_eq!(other_language(LanguageView::English), LanguageView::German);
        assert_eq!(other_language(LanguageView::German), LanguageView::English);
    }
}
