//! Starts lazymum: the database, the engine and the window.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use application::engine::start_engine;
use infrastructure::sqlite::SqliteDatabase;
use lazymum::LocalPorts;
use ui::connection::Repainter;

fn main() -> ExitCode {
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => return fail(&format!("can't start: {error}")),
    };
    let database_path = match database_path() {
        Ok(path) => path,
        Err(message) => return fail(&message),
    };
    let database = match runtime.block_on(SqliteDatabase::open(&database_path)) {
        Ok(database) => database,
        Err(error) => {
            return fail(&format!("can't open {}: {error}", database_path.display()));
        }
    };

    let _runtime_context = runtime.enter();
    let engine = start_engine(Arc::new(LocalPorts::new(database)));
    let repainter = Repainter::default();
    let connection = lazymum::bridge::connect(engine, runtime.handle(), repainter.clone());
    match ui::run(connection, repainter) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&format!("the window failed: {error}")),
    }
}

/// Where the database lives, e.g. `~/.local/share/lazymum/lazymum.db` on Linux.
fn database_path() -> Result<PathBuf, String> {
    let folder = dirs::data_dir()
        .ok_or("no folder for application data found")?
        .join("lazymum");
    std::fs::create_dir_all(&folder)
        .map_err(|error| format!("can't create {}: {error}", folder.display()))?;
    Ok(folder.join("lazymum.db"))
}

fn fail(message: &str) -> ExitCode {
    eprintln!("lazymum {message}");
    ExitCode::FAILURE
}
