//! Cards: white rounded blocks, laid out in as many columns as fit or one below the other.

use eframe::egui::{self, Color32, CornerRadius, Margin, Shadow, Stroke};

use crate::theme;

/// Narrowest a tile gets before the tiles take one column less.
const MINIMUM_TILE_WIDTH: f32 = 320.0;
/// Space inside a card.
const CARD_MARGIN: i8 = 24;
/// Space between cards.
pub(crate) const CARD_SPACING: f32 = 20.0;

/// How many tiles of at least `minimum_width` fit next to each other, at least one.
pub(crate) fn columns_that_fit(available_width: f32, minimum_width: f32, spacing: f32) -> usize {
    (((available_width + spacing) / (minimum_width + spacing)).floor() as usize).max(1)
}

/// Draws one card per item, filling the width evenly.
pub(crate) fn tiles<T>(
    ui: &mut egui::Ui,
    items: &[T],
    mut add_tile: impl FnMut(&mut egui::Ui, &T),
) {
    let available_width = ui.available_width();
    let columns = columns_that_fit(available_width, MINIMUM_TILE_WIDTH, CARD_SPACING);
    let tile_width = (available_width - CARD_SPACING * (columns - 1) as f32) / columns as f32;
    for row in items.chunks(columns) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = CARD_SPACING;
            for item in row {
                card(ui, tile_width, |ui| add_tile(ui, item));
            }
        });
        ui.add_space(CARD_SPACING - ui.spacing().item_spacing.y);
    }
}

/// Content at most `maximum_width` wide, on the left like a document.
pub(crate) fn page<R>(
    ui: &mut egui::Ui,
    maximum_width: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let width = ui.available_width().min(maximum_width);
    ui.vertical(|ui| {
        ui.set_max_width(width);
        add_contents(ui)
    })
    .inner
}

/// A single card of `width`.
pub(crate) fn card<R>(
    ui: &mut egui::Ui,
    width: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let frame = egui::Frame::new()
        .fill(theme::SURFACE)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(CornerRadius::same(theme::CARD_CORNER_RADIUS))
        .inner_margin(Margin::same(CARD_MARGIN))
        .shadow(Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(150, 110, 80, 14),
        });
    frame
        .show(ui, |ui| {
            ui.set_width(width - 2.0 * f32::from(CARD_MARGIN) - 2.0);
            // Tiles sit in a row, but what a card shows is always stacked from top to bottom.
            ui.vertical(add_contents).inner
        })
        .inner
}

/// A card as wide as the space allows.
pub(crate) fn full_width_card<R>(
    ui: &mut egui::Ui,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    card(ui, ui.available_width(), add_contents)
}

#[cfg(test)]
mod tests {
    use test_case::test_case;

    use super::*;

    #[test_case(300.0, 1 ; "narrower than one tile")]
    #[test_case(665.0, 2 ; "exactly two tiles with spacing")]
    #[test_case(1000.0, 2 ; "not quite three tiles")]
    #[test_case(1010.0, 3 ; "three tiles")]
    fn should_fit_as_many_columns_as_the_width_allows(available_width: f32, expected: usize) {
        assert_eq!(columns_that_fit(available_width, 320.0, 25.0), expected);
    }

    #[test]
    fn should_stack_what_a_tile_shows_from_top_to_bottom() {
        let context = egui::Context::default();
        let mut rects = Vec::new();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1200.0, 800.0),
            )),
            ..Default::default()
        };

        let mut output = context.run_ui(input, |ui| {
            rects.clear();
            tiles(ui, &[1, 2], |ui, _| {
                rects.push(ui.label("Blue stick").rect);
                rects.push(ui.label("Used by Documents").rect);
                ui.horizontal(|ui| {
                    ui.add_space(48.0);
                    ui.vertical(|ui| rects.push(ui.label("/media/stick").rect));
                });
            });
        });
        // Nothing is drawn, so the fonts the frame prepared are thrown away.
        output.textures_delta.clear();

        let [name, used_by, location, ..] = rects[..] else {
            panic!("all labels are shown");
        };
        assert!(
            location.height() < 2.0 * name.height(),
            "a short location next to an icon stays on one line"
        );
        assert!(
            used_by.min.y >= name.max.y,
            "the second line is below the first, not next to it"
        );
        assert_eq!(used_by.min.x, name.min.x, "both lines start at the left");
    }
}
