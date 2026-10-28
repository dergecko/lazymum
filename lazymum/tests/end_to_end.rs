//! The whole app with its real adapters, on a temporary folder and a real database file.

#![allow(clippy::unwrap_used, reason = "test helpers should fail loudly")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use api::ids::BackupPlanId;
use api::messages::{Command, CommandAccepted, Event, Query, QueryResult};
use api::views::{
    DestinationChoiceView, HistoryEntryView, OutcomeView, PlanWithGroupsView, UsbTriggerModeView,
};
use application::engine::{EngineHandle, start_engine};
use application::ports::this_computer::ComputerIdRepository;
use domain::ids::ComputerId;
use filetime::FileTime;
use infrastructure::sqlite::SqliteDatabase;
use lazymum::LocalPorts;
use tempfile::TempDir;
use tokio::sync::broadcast;

/// Longest a test waits for the engine before failing instead of hanging.
const PATIENCE: Duration = Duration::from_secs(30);

struct App {
    _folder: TempDir,
    root: PathBuf,
    engine: EngineHandle,
    events: broadcast::Receiver<Event>,
}

impl App {
    async fn start() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(folder.path()).unwrap();
        std::fs::create_dir_all(root.join("home")).unwrap();
        std::fs::create_dir_all(root.join("nas")).unwrap();
        let (engine, events) = start_on(&root).await;
        Self {
            _folder: folder,
            root,
            engine,
            events,
        }
    }

    async fn restart(self) -> Self {
        let Self {
            _folder,
            root,
            engine,
            ..
        } = self;
        drop(engine);
        let (engine, events) = start_on(&root).await;
        Self {
            _folder,
            root,
            engine,
            events,
        }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    fn write_file(&self, relative: &str, contents: &[u8], modified_second: i64) {
        let path = self.path(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, contents).unwrap();
        filetime::set_file_mtime(
            &path,
            FileTime::from_unix_time(1_774_692_000 + modified_second, 0),
        )
        .unwrap();
    }

    async fn command(&self, command: Command) -> CommandAccepted {
        tokio::time::timeout(PATIENCE, self.engine.command(command))
            .await
            .expect("the engine answers")
            .expect("the command is accepted")
    }

    async fn create_plan(&self, versions_to_keep: u8) -> BackupPlanId {
        let CommandAccepted::PlanCreated(plan_id) = self
            .command(Command::CreatePlanWithNewGroups {
                new_plan: PlanWithGroupsView {
                    name: "Daily".to_string(),
                    source_folders: vec![self.path("home")],
                    destinations: vec![DestinationChoiceView::NewFolder {
                        path: self.path("nas"),
                    }],
                    schedule: None,
                    versions_to_keep,
                    usb_trigger_mode: UsbTriggerModeView::StartAtOnce,
                    source_group_suffix: " (folders)".to_string(),
                    destination_group_suffix: " (destinations)".to_string(),
                },
            })
            .await
        else {
            panic!("plan not created");
        };
        plan_id
    }

    /// Runs the plan and returns its events up to the end of the run.
    async fn run(&mut self, plan_id: BackupPlanId) -> Vec<Event> {
        self.command(Command::RunPlanNow { plan_id }).await;
        let mut events = Vec::new();
        loop {
            let event = tokio::time::timeout(PATIENCE, self.events.recv())
                .await
                .expect("the run finishes")
                .expect("no events were missed");
            let is_end = event == Event::RunFinished { plan_id };
            events.push(event);
            if is_end {
                return events;
            }
        }
    }

    /// The folder whose marker names the plan, as the engine finds it.
    fn plan_folder(&self, plan_id: BackupPlanId) -> PathBuf {
        let backups_folder = self.path("nas/lazymum");
        std::fs::read_dir(&backups_folder)
            .into_iter()
            .flatten()
            .map(|entry| entry.unwrap().path())
            .find(|folder| {
                std::fs::read_to_string(folder.join(".lazymum-plan"))
                    .is_ok_and(|marker| marker.contains(&format!("plan_id={}", plan_id.0)))
            })
            .unwrap_or_else(|| backups_folder.join("Daily"))
    }

    /// Writes the plan's marker into its folder, as the first run on the destination does.
    fn mark_plan_folder(&self, plan_id: BackupPlanId) {
        let plan_folder = self.plan_folder(plan_id);
        std::fs::create_dir_all(&plan_folder).unwrap();
        let marker = format!("lazymum-plan\nversion=1\nplan_id={}\n", plan_id.0);
        std::fs::write(plan_folder.join(".lazymum-plan"), marker).unwrap();
    }

    fn snapshot_names(&self, plan_id: BackupPlanId) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.plan_folder(plan_id))
            .map(|entries| {
                entries
                    .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.retain(|name| name != ".lazymum-plan");
        names.sort();
        names
    }

    /// Where a file below `home` ends up inside a snapshot, below the source name `home`.
    fn in_snapshot(&self, plan_id: BackupPlanId, snapshot: &str, home_relative: &str) -> PathBuf {
        self.plan_folder(plan_id)
            .join(snapshot)
            .join("home")
            .join(home_relative)
    }

    /// Every file in a snapshot, `/`-separated and sorted, relative to the `home` source.
    fn files_in_snapshot(&self, plan_id: BackupPlanId, snapshot: &str) -> Vec<String> {
        let home = self.in_snapshot(plan_id, snapshot, "");
        let mut files = Vec::new();
        collect_files(&home, &home, &mut files);
        files.sort();
        files
    }

    async fn history(&self, plan_id: BackupPlanId) -> Vec<HistoryEntryView> {
        match self
            .engine
            .query(Query::GetHistory {
                plan_id,
                page_number: 0,
                page_size: 50,
            })
            .await
        {
            QueryResult::History(entries) => entries,
            other => panic!("no history: {other:?}"),
        }
    }
}

/// The id the test gives the computer, so it can name the computer's unfinished snapshots.
fn computer_id() -> ComputerId {
    "00000000-0000-0000-0000-000000000384".parse().unwrap()
}

async fn start_on(root: &Path) -> (EngineHandle, broadcast::Receiver<Event>) {
    let database = SqliteDatabase::open(&root.join("lazymum.db"))
        .await
        .unwrap();
    database.save(computer_id()).await.unwrap();
    let engine = start_engine(Arc::new(LocalPorts::new(database)));
    let events = engine.subscribe();
    (engine, events)
}

fn collect_files(base: &Path, folder: &Path, files: &mut Vec<String>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_files(base, &path, files);
        } else {
            let relative = path.strip_prefix(base).unwrap();
            let components: Vec<String> = relative
                .components()
                .map(|component| component.as_os_str().to_string_lossy().into_owned())
                .collect();
            files.push(components.join("/"));
        }
    }
}

fn read(path: &Path) -> String {
    String::from_utf8(std::fs::read(path).unwrap()).unwrap()
}

#[tokio::test]
async fn should_back_up_change_and_prune_real_files() {
    let mut app = App::start().await;
    app.write_file("home/notes.txt", b"first version", 100);
    app.write_file("home/keep.txt", b"never changes", 100);
    app.write_file("home/photos/beach.jpg", b"sand", 100);
    let plan_id = app.create_plan(2).await;

    app.run(plan_id).await;
    let first = app.snapshot_names(plan_id).remove(0);
    app.write_file("home/notes.txt", b"second version", 200);
    std::fs::remove_file(app.path("home/photos/beach.jpg")).unwrap();
    app.write_file("home/new.txt", b"added", 200);
    app.run(plan_id).await;
    let second = app.snapshot_names(plan_id).remove(1);

    assert_eq!(
        app.files_in_snapshot(plan_id, &first),
        vec!["keep.txt", "notes.txt", "photos/beach.jpg"]
    );
    assert_eq!(
        app.files_in_snapshot(plan_id, &second),
        vec!["keep.txt", "new.txt", "notes.txt"]
    );
    assert_eq!(
        read(&app.in_snapshot(plan_id, &first, "notes.txt")),
        "first version"
    );
    assert_eq!(
        read(&app.in_snapshot(plan_id, &second, "notes.txt")),
        "second version"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let inode = |snapshot: &str| {
            std::fs::metadata(app.in_snapshot(plan_id, snapshot, "keep.txt"))
                .unwrap()
                .ino()
        };
        assert_eq!(
            inode(&first),
            inode(&second),
            "the unchanged file is hard linked"
        );
    }

    app.run(plan_id).await;

    let snapshots = app.snapshot_names(plan_id);
    assert_eq!(
        snapshots.len(),
        2,
        "the oldest of three snapshots is pruned"
    );
    assert!(!snapshots.contains(&first));
    let history = app.history(plan_id).await;
    assert_eq!(history.len(), 3);
    assert!(
        history
            .iter()
            .all(|entry| entry.outcome == Some(OutcomeView::Success))
    );
}

#[tokio::test]
async fn should_finish_an_interrupted_snapshot_exactly_like_a_fresh_one() {
    let mut app = App::start().await;
    app.write_file("home/a.txt", b"already copied", 100);
    app.write_file("home/b.txt", b"not copied yet", 100);
    let plan_id = app.create_plan(3).await;
    let interrupted = "2026-01-01T00-00-00+0000";
    let unfinished = format!("{interrupted}.partial-{}", computer_id());
    app.mark_plan_folder(plan_id);
    let copied = app.in_snapshot(plan_id, &unfinished, "a.txt");
    std::fs::create_dir_all(copied.parent().unwrap()).unwrap();
    std::fs::copy(app.path("home/a.txt"), &copied).unwrap();
    filetime::set_file_mtime(&copied, FileTime::from_unix_time(1_774_692_100, 0)).unwrap();
    std::fs::write(
        app.in_snapshot(plan_id, &unfinished, "b.txt.lazymum-incomplete"),
        b"half",
    )
    .unwrap();
    std::fs::write(
        app.in_snapshot(plan_id, &unfinished, "deleted.txt"),
        b"gone at the source",
    )
    .unwrap();

    let events = app.run(plan_id).await;

    assert!(events.iter().any(|event| matches!(
        event,
        Event::RunStarted {
            is_resumed: true,
            ..
        }
    )));
    assert_eq!(app.snapshot_names(plan_id), vec![interrupted.to_string()]);
    assert_eq!(
        app.files_in_snapshot(plan_id, interrupted),
        vec!["a.txt", "b.txt"]
    );
    assert_eq!(
        read(&app.in_snapshot(plan_id, interrupted, "a.txt")),
        "already copied"
    );
    assert_eq!(
        read(&app.in_snapshot(plan_id, interrupted, "b.txt")),
        "not copied yet"
    );
    let history = app.history(plan_id).await;
    assert_eq!(history[0].outcome, Some(OutcomeView::Success));
    assert_eq!(
        history[0]
            .statistics
            .map(|statistics| statistics.bytes_copied),
        Some(14),
        "only the missing file was copied"
    );
}

#[tokio::test]
async fn should_keep_configuration_and_history_across_restarts() {
    let mut app = App::start().await;
    app.write_file("home/a.txt", b"a", 100);
    let plan_id = app.create_plan(3).await;
    app.run(plan_id).await;

    let app = app.restart().await;

    let plans = match app.engine.query(Query::ListPlans).await {
        QueryResult::Plans(plans) => plans,
        other => panic!("no plans: {other:?}"),
    };
    assert_eq!(plans.len(), 1);
    assert_eq!(plans[0].id, plan_id);
    let history = app.history(plan_id).await;
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].outcome, Some(OutcomeView::Success));
}

#[tokio::test]
async fn should_show_a_folder_picked_for_a_plan_as_a_backup_place_with_its_plan() {
    let mut app = App::start().await;
    app.write_file("home/notes.txt", b"first version", 100);
    let plan_id = app.create_plan(2).await;
    app.run(plan_id).await;

    let places = match app.engine.query(Query::GetBackupPlacesOverview).await {
        QueryResult::BackupPlacesOverview(places) => places,
        other => panic!("no overview: {other:?}"),
    };

    assert_eq!(places.len(), 1);
    assert_eq!(places[0].place.name, "nas");
    assert_eq!(places[0].used_by, vec!["Daily".to_string()]);
    assert_eq!(places[0].location, Some(app.path("nas")));
    assert!(places[0].free_space_in_bytes.is_some_and(|free| free > 0));
}
