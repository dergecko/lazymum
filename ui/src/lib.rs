//! egui user interface. Talks to the engine only through `api` messages.

mod app;
pub mod connection;
pub mod drives;
pub mod history;
pub mod localization;
pub mod text;
pub mod view_model;
mod views;
pub mod wizard;

use api::views::LanguageView;
use connection::{Connection, Repainter};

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
        eframe::NativeOptions::default(),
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
