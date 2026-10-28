//! Starts lazymum: the database, the engine and the window.
// Release builds open no console window next to the GUI on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;
use std::sync::Arc;

use application::engine::start_engine;
use clap::Parser;
use infrastructure::sqlite::SqliteDatabase;
use lazymum::LocalPorts;
use lazymum::settings::{CommandLine, Settings};
use ui::connection::Repainter;

fn main() -> ExitCode {
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => return fail(&format!("can't start: {error}")),
    };
    let command_line = CommandLine::parse();
    let Some(defaults) = Settings::defaults() else {
        return fail("can't find a folder for application data");
    };
    let settings = match Settings::load(&command_line, defaults) {
        Ok(settings) => settings,
        Err(error) => return fail(&format!("has invalid settings: {error}")),
    };
    let forced_language = match settings.language.as_deref() {
        None => None,
        Some(code) => match ui::localization::language_for_code(code) {
            Some(language) => Some(language),
            None => return fail(&format!("has no language `{code}`, use `en` or `de`")),
        },
    };
    let database_path = settings.database;
    if let Some(folder) = database_path.parent()
        && let Err(error) = std::fs::create_dir_all(folder)
    {
        return fail(&format!("can't create {}: {error}", folder.display()));
    }
    let database = match runtime.block_on(SqliteDatabase::open(&database_path)) {
        Ok(database) => database,
        Err(error) => {
            return fail(&format!("can't open {}: {error}", database_path.display()));
        }
    };

    let _runtime_context = runtime.enter();
    let engine = start_engine(Arc::new(LocalPorts::new(database)));
    let repainter = Repainter::default();
    let connection = lazymum::ui_connection::connect(engine, runtime.handle(), repainter.clone());
    match ui::run(connection, repainter, forced_language) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&format!("the window failed: {error}")),
    }
}

fn fail(message: &str) -> ExitCode {
    eprintln!("lazymum {message}");
    // Without a console on Windows, stderr goes nowhere.
    #[cfg(windows)]
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("lazymum")
        .set_description(format!("lazymum {message}"))
        .show();
    ExitCode::FAILURE
}
