//! The window's own title bar and edges, since the system's bar can't take the theme's colours.

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, Id, PointerButton, Rect, ResizeDirection, Sense,
    Stroke, StrokeKind, ViewportCommand, pos2, vec2,
};

use crate::localization::Localization;
use crate::theme;

/// Height of the strip at the top that moves the window.
pub(crate) const TITLE_BAR_HEIGHT: f32 = 40.0;
/// Width and height of a window button.
const BUTTON_SIZE: f32 = 28.0;
/// Space between the window buttons and from the window's edge.
const BUTTON_SPACING: f32 = 8.0;
/// Width and height of the symbol inside a window button.
const SYMBOL_SIZE: f32 = 10.0;
/// Width of the strips along the edges that resize the window.
const RESIZE_EDGE_WIDTH: f32 = 6.0;

/// Makes the strip at the top of `window` move the window, and double clicking it maximize or restore.
///
/// Call it before drawing the panels, so the widgets inside the strip still get their clicks.
pub(crate) fn drag_area(ui: &mut egui::Ui, window: Rect) {
    let strip = Rect::from_min_size(window.min, vec2(window.width(), TITLE_BAR_HEIGHT));
    let response = ui.interact(strip, Id::new("title_bar"), Sense::click_and_drag());
    if response.double_clicked() {
        let is_maximized = is_maximized(ui);
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
    } else if response.drag_started_by(PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

/// What a window button does, which also decides its symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum WindowButton {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// Draws minimize, maximize and close in the top right corner of `window`.
pub(crate) fn window_buttons(ui: &mut egui::Ui, window: Rect, localization: &Localization) {
    let is_maximized = is_maximized(ui);
    let middle = if is_maximized {
        WindowButton::Restore
    } else {
        WindowButton::Maximize
    };
    let top = window.top() + (TITLE_BAR_HEIGHT - BUTTON_SIZE) / 2.0;
    let mut right = window.right() - BUTTON_SPACING;
    for button in [WindowButton::Close, middle, WindowButton::Minimize] {
        let rect = Rect::from_min_size(
            pos2(right - BUTTON_SIZE, top),
            vec2(BUTTON_SIZE, BUTTON_SIZE),
        );
        right -= BUTTON_SIZE + BUTTON_SPACING;
        let (key, command) = match button {
            WindowButton::Minimize => ("window-minimize", ViewportCommand::Minimized(true)),
            WindowButton::Maximize => ("window-maximize", ViewportCommand::Maximized(true)),
            WindowButton::Restore => ("window-restore", ViewportCommand::Maximized(false)),
            WindowButton::Close => ("window-close", ViewportCommand::Close),
        };
        if window_button(ui, rect, button)
            .on_hover_text(localization.text(key))
            .clicked()
        {
            ui.ctx().send_viewport_cmd(command);
        }
    }
}

/// A round button that only shows its background while pointed at, terracotta for closing.
fn window_button(ui: &mut egui::Ui, rect: Rect, button: WindowButton) -> egui::Response {
    let response = ui.interact(rect, Id::new(("window_button", button)), Sense::click());
    let (fill, color) = match (response.hovered(), button) {
        (true, WindowButton::Close) => (theme::FAILURE, Color32::WHITE),
        (true, _) => (theme::SIDEBAR_SELECTED, theme::TEXT),
        (false, _) => (Color32::TRANSPARENT, theme::MUTED_TEXT),
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(u8::MAX), fill);
    let stroke = Stroke::new(1.5, color);
    let center = rect.center();
    let half = SYMBOL_SIZE / 2.0;
    let symbol = Rect::from_center_size(center, vec2(SYMBOL_SIZE, SYMBOL_SIZE));
    match button {
        WindowButton::Minimize => {
            painter.line_segment(
                [
                    pos2(center.x - half, center.y),
                    pos2(center.x + half, center.y),
                ],
                stroke,
            );
        }
        WindowButton::Maximize => {
            painter.rect_stroke(symbol, CornerRadius::same(2), stroke, StrokeKind::Middle);
        }
        WindowButton::Restore => {
            // A square with the top and right edge of a second one behind it.
            let shift = SYMBOL_SIZE / 4.0;
            let front = Rect::from_min_max(
                symbol.left_top() + vec2(0.0, shift),
                symbol.right_bottom() - vec2(shift, 0.0),
            );
            let back = front.translate(vec2(shift, -shift));
            painter.line_segment([back.left_top(), back.right_top()], stroke);
            painter.line_segment([back.right_top(), back.right_bottom()], stroke);
            painter.rect_stroke(front, CornerRadius::same(2), stroke, StrokeKind::Middle);
        }
        WindowButton::Close => {
            painter.line_segment([symbol.left_top(), symbol.right_bottom()], stroke);
            painter.line_segment([symbol.right_top(), symbol.left_bottom()], stroke);
        }
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Makes the edges and corners of `window` resize it, unless it is maximized.
///
/// Call it after everything else, so the edges win over the widgets below them.
pub(crate) fn resize_edges(ui: &mut egui::Ui, window: Rect) {
    if is_maximized(ui) {
        return;
    }
    let width = RESIZE_EDGE_WIDTH;
    let corner = 2.0 * width;
    let (left, right, top, bottom) = (window.left(), window.right(), window.top(), window.bottom());
    let edges = [
        (
            Rect::from_min_max(pos2(left, top), pos2(left + corner, top + corner)),
            ResizeDirection::NorthWest,
            CursorIcon::ResizeNorthWest,
        ),
        (
            Rect::from_min_max(pos2(right - corner, top), pos2(right, top + corner)),
            ResizeDirection::NorthEast,
            CursorIcon::ResizeNorthEast,
        ),
        (
            Rect::from_min_max(pos2(left, bottom - corner), pos2(left + corner, bottom)),
            ResizeDirection::SouthWest,
            CursorIcon::ResizeSouthWest,
        ),
        (
            Rect::from_min_max(pos2(right - corner, bottom - corner), pos2(right, bottom)),
            ResizeDirection::SouthEast,
            CursorIcon::ResizeSouthEast,
        ),
        (
            Rect::from_min_max(pos2(left + corner, top), pos2(right - corner, top + width)),
            ResizeDirection::North,
            CursorIcon::ResizeNorth,
        ),
        (
            Rect::from_min_max(
                pos2(left + corner, bottom - width),
                pos2(right - corner, bottom),
            ),
            ResizeDirection::South,
            CursorIcon::ResizeSouth,
        ),
        (
            Rect::from_min_max(
                pos2(left, top + corner),
                pos2(left + width, bottom - corner),
            ),
            ResizeDirection::West,
            CursorIcon::ResizeWest,
        ),
        (
            Rect::from_min_max(
                pos2(right - width, top + corner),
                pos2(right, bottom - corner),
            ),
            ResizeDirection::East,
            CursorIcon::ResizeEast,
        ),
    ];
    for (index, (rect, direction, cursor)) in edges.into_iter().enumerate() {
        let response = ui
            .interact(rect, Id::new(("resize_edge", index)), Sense::drag())
            .on_hover_cursor(cursor);
        if response.drag_started_by(PointerButton::Primary) {
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
}

fn is_maximized(ui: &egui::Ui) -> bool {
    ui.input(|input| input.viewport().maximized.unwrap_or(false))
}
