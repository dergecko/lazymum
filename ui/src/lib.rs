//! egui user interface. Talks to the engine only through `api` messages.

pub mod adoption;
mod app;
pub mod connection;
pub mod history;
mod illustrations;
pub mod localization;
pub mod places;
pub mod plan_editor;
pub mod text;
mod theme;
pub mod view_model;
mod views;
mod window_frame;
pub mod wizard;

use api::views::LanguageView;
use connection::{Connection, Repainter};

/// Size the window opens with, room for the sidebar next to a plan card.
const WINDOW_SIZE: [f32; 2] = [1200.0, 820.0];
/// Smallest the window gets, so the sidebar and a card still fit.
const MINIMUM_WINDOW_SIZE: [f32; 2] = [900.0, 600.0];

/// The app's icon, for the window.
fn application_icon() -> eframe::egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
        .expect("the bundled icon is a valid png")
}

/// Opens the window and runs until the user closes it.
///
/// `forced_language` comes from the command line or environment and wins over the stored choice.
pub fn run(
    connection: Connection,
    repainter: Repainter,
    forced_language: Option<LanguageView>,
) -> eframe::Result {
    eframe::run_native(
        "lazymum",
        eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default()
                .with_inner_size(WINDOW_SIZE)
                .with_min_inner_size(MINIMUM_WINDOW_SIZE)
                .with_decorations(false)
                .with_icon(application_icon()),
            ..Default::default()
        },
        Box::new(move |creation_context| {
            Ok(Box::new(app::LazymumApp::new(
                creation_context,
                connection,
                &repainter,
                forced_language,
            )))
        }),
    )
}
