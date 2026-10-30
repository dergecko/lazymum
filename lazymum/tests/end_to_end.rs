//! The whole app with its real adapters, on a temporary folder and a real database file.

#![allow(clippy::unwrap_used, reason = "test helpers should fail loudly")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use api::ids::BackupPlanId;
use api::messages::{
    Command, CommandAccepted, CommandRejected, Event, Query, QueryResult, RejectionReason,
};
use api::views::{
    DestinationChoiceView, HistoryEntryView, OutcomeView, PlanAdoptionView, PlanChoicesView,
    PlanOptionsView, PlanView, SourceView, TriggerView, UsbTriggerModeView,
};
use application::engine::{EngineHandle, start_engine};
use application::ports::backup_metadata::BackupMetadata;
use application::ports::this_computer::ComputerIdRepository;
use domain::absolute_path::AbsolutePath;
use domain::ids::ComputerId;
use domain::relative_path::RelativePath;
use domain::snapshot::plan_marker::PlanMarker;
use filetime::FileTime;
use infrastructure::backup_metadata::JsonBackupMetadata;
use infrastructure::sqlite::SqliteDatabase;
use lazymum::LocalPorts;
use tempfile::TempDir;
use tokio::sync::broadcast;

/// Longest a test waits for the engine before failing instead of hanging.
const PATIENCE: Duration = Duration::from_secs(30);

/// One computer running lazymum, with its own folder, database and id.
struct App {
    _folder: TempDir,
    root: PathBuf,
    /// The folder backups go to, `nas` in the computer's own folder unless it shares another's.
    nas: PathBuf,
    computer_id: ComputerId,
    engine: EngineHandle,
    events: broadcast::Receiver<Event>,
}

impl App {
    async fn start() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(folder.path()).unwrap();
        let nas = root.join("nas");
        std::fs::create_dir_all(&nas).unwrap();
        Self::start_in(folder, nas, computer_id()).await
    }

    /// A second computer backing up to the same `nas` folder.
    async fn start_sharing(nas: PathBuf, computer_id: ComputerId) -> Self {
        Self::start_in(tempfile::tempdir().unwrap(), nas, computer_id).await
    }

    async fn start_in(folder: TempDir, nas: PathBuf, computer_id: ComputerId) -> Self {
        let root = dunce::canonicalize(folder.path()).unwrap();
        std::fs::create_dir_all(root.join("home")).unwrap();
        let (engine, events) = start_on(&root, computer_id).await;
        Self {
            _folder: folder,
            root,
            nas,
            computer_id,
            engine,
            events,
        }
    }

    async fn restart(self) -> Self {
        let Self {
            _folder,
            root,
            nas,
            computer_id,
            engine,
            ..
        } = self;
        drop(engine);
        let (engine, events) = start_on(&root, computer_id).await;
        Self {
            _folder,
            root,
            nas,
            computer_id,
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
            .command(Command::CreatePlan {
                plan: PlanChoicesView {
                    name: "Daily".to_string(),
                    source_folders: vec![self.path("home")],
                    destinations: vec![DestinationChoiceView::NewFolder {
                        path: self.nas.clone(),
                    }],
                    options: PlanOptionsView {
                        schedule: None,
                        versions_to_keep,
                        usb_trigger_mode: UsbTriggerModeView::StartAtOnce,
                    },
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
        self.command(Command::RunPlanNow {
            plan_id,
            even_if_sync_waits: false,
        })
        .await;
        self.events_until_run_finished(plan_id).await
    }

    /// Syncs the plan from another computer's newest backup and returns its events up to the end.
    async fn sync(&mut self, plan_id: BackupPlanId) -> Vec<Event> {
        self.command(Command::SyncPlanNow { plan_id }).await;
        self.events_until_run_finished(plan_id).await
    }

    async fn plans(&self) -> Vec<PlanView> {
        match self.engine.query(Query::ListPlans).await {
            QueryResult::Plans(plans) => plans,
            other => panic!("no plans: {other:?}"),
        }
    }

    async fn events_until_run_finished(&mut self, plan_id: BackupPlanId) -> Vec<Event> {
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
        let backups_folder = self.nas.join("lazymum");
        std::fs::read_dir(&backups_folder)
            .into_iter()
            .flatten()
            .map(|entry| entry.unwrap().path())
            .find(|folder| {
                std::fs::read_to_string(folder.join(".lazymum-plan"))
                    .is_ok_and(|marker| marker.contains(&plan_id.0.to_string()))
            })
            .unwrap_or_else(|| backups_folder.join("Daily"))
    }

    /// Writes the plan's marker into its folder, as the first run on the destination does.
    async fn mark_plan_folder(&self, plan_id: BackupPlanId) {
        let plan_folder = AbsolutePath::new(self.plan_folder(plan_id)).unwrap();
        let marker = PlanMarker {
            plan_id: domain::ids::BackupPlanId::from_uuid(plan_id.0),
            plan_name: None,
            retention_policy: None,
        };
        JsonBackupMetadata
            .write_plan_marker(&plan_folder, &marker)
            .await
            .unwrap();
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

async fn start_on(
    root: &Path,
    computer_id: ComputerId,
) -> (EngineHandle, broadcast::Receiver<Event>) {
    let database = SqliteDatabase::open(&root.join("lazymum.db"))
        .await
        .unwrap();
    database.save(computer_id).await.unwrap();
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
            let relative = RelativePath::from_path(path.strip_prefix(base).unwrap()).unwrap();
            files.push(relative.as_str().to_string());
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

    app.write_file("home/notes.txt", b"third version", 300);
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
    app.mark_plan_folder(plan_id).await;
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

/// A second computer sharing the desktop's backup place.
async fn start_laptop_sharing(desktop: &App) -> App {
    let laptop_id = "00000000-0000-0000-0000-000000000385".parse().unwrap();
    App::start_sharing(desktop.nas.clone(), laptop_id).await
}

/// Sets the plan up on the laptop with `Documents` as its folder and brings the desktop's backup there.
async fn set_up_and_sync(mut laptop: App, plan_id: BackupPlanId) -> App {
    laptop
        .command(Command::AdoptPlan {
            adoption: PlanAdoptionView {
                plan_id,
                name: "Daily".to_string(),
                sources: vec![SourceView {
                    name: "home".to_string(),
                    folder: laptop.path("Documents"),
                }],
                destinations: vec![DestinationChoiceView::NewFolder {
                    path: laptop.nas.clone(),
                }],
                options: PlanOptionsView {
                    schedule: None,
                    versions_to_keep: 5,
                    usb_trigger_mode: UsbTriggerModeView::StartAtOnce,
                },
            },
        })
        .await;
    assert!(laptop.plans().await[0].waiting_sync.is_some());
    laptop.sync(plan_id).await;
    laptop
}

#[tokio::test]
async fn should_sync_two_computers_through_one_place() {
    let mut desktop = App::start().await;
    desktop.write_file("home/notes.txt", b"from the desktop", 100);
    desktop.write_file("home/old.txt", b"deleted on the laptop", 100);
    let plan_id = desktop.create_plan(5).await;
    desktop.run(plan_id).await;
    let laptop = start_laptop_sharing(&desktop).await;

    let QueryResult::PlansOnPlace { plans: found, .. } = laptop
        .engine
        .query(Query::ListPlansOnPlace {
            folder: laptop.nas.clone(),
        })
        .await
    else {
        panic!("no plans on the place");
    };
    assert_eq!(found[0].plan_id, plan_id);
    let source_names = &found[0].newest_backup.as_ref().unwrap().source_names;
    assert_eq!(source_names, &["home".to_string()]);
    let mut laptop = set_up_and_sync(laptop, plan_id).await;
    assert_eq!(
        read(&laptop.path("Documents/notes.txt")),
        "from the desktop"
    );
    assert!(laptop.plans().await[0].waiting_sync.is_none());
    desktop.run(plan_id).await;
    assert!(
        laptop.plans().await[0].waiting_sync.is_none(),
        "a desktop backup without changes leaves nothing to sync"
    );

    laptop.write_file("Documents/notes.txt", b"changed on the laptop", 200);
    std::fs::remove_file(laptop.path("Documents/old.txt")).unwrap();
    laptop.write_file("Documents/new.txt", b"added on the laptop", 200);
    laptop.run(plan_id).await;
    let waiting = desktop.plans().await[0].waiting_sync.clone();
    desktop.sync(plan_id).await;

    assert!(
        waiting.is_some(),
        "the desktop sees the laptop's backup waiting"
    );
    assert_eq!(
        read(&desktop.path("home/notes.txt")),
        "changed on the laptop"
    );
    assert_eq!(read(&desktop.path("home/new.txt")), "added on the laptop");
    assert!(!desktop.path("home/old.txt").exists());
    assert!(desktop.plans().await[0].waiting_sync.is_none());
    let names = desktop.snapshot_names(plan_id);
    assert_eq!(
        names.len(),
        2,
        "the desktop's and the laptop's backup, neither had changes to keep before syncing: {names:?}"
    );
}

#[tokio::test]
async fn should_ask_to_sync_and_tell_which_files_changed_on_both_computers() {
    let mut desktop = App::start().await;
    desktop.write_file("home/notes.txt", b"from the desktop", 100);
    let plan_id = desktop.create_plan(5).await;
    desktop.run(plan_id).await;
    let mut laptop = set_up_and_sync(start_laptop_sharing(&desktop).await, plan_id).await;
    desktop.write_file("home/notes.txt", b"changed on the desktop", 200);
    desktop.run(plan_id).await;
    laptop.write_file("Documents/notes.txt", b"changed on the laptop", 210);

    let backup_now = laptop
        .engine
        .command(Command::RunPlanNow {
            plan_id,
            even_if_sync_waits: false,
        })
        .await;
    laptop.sync(plan_id).await;

    assert!(
        matches!(
            backup_now,
            Err(CommandRejected {
                reason: RejectionReason::SyncWaiting { .. }
            })
        ),
        "{backup_now:?}"
    );
    assert_eq!(
        read(&laptop.path("Documents/notes.txt")),
        "changed on the desktop"
    );
    // The history lists the newest first, so this is the second sync.
    let history = laptop.history(plan_id).await;
    let sync = history
        .iter()
        .find(|entry| entry.trigger == TriggerView::Sync)
        .unwrap();
    assert_eq!(sync.replaced_local_files, ["home/notes.txt"]);
    let kept = laptop.snapshot_names(plan_id).iter().any(|snapshot| {
        let file = laptop.in_snapshot(plan_id, snapshot, "notes.txt");
        file.exists() && read(&file) == "changed on the laptop"
    });
    assert!(kept, "the laptop's version is kept in a backup");
}
