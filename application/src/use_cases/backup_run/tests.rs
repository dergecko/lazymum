use std::num::NonZeroU8;
use std::sync::Arc;

use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_plan::BackupPlan;
use domain::configuration::destination_group::{Destination, DestinationGroup};
use domain::configuration::retention_policy::RetentionPolicy;
use domain::configuration::source_group::SourceGroup;
use domain::ids::{BackupPlanId, DestinationGroupId, ExecutionRecordId, SourceGroupId};
use domain::name::Name;
use domain::relative_path::RelativePath;
use domain::run::execution_record::{
    ExecutionRecord, FailedFile, FailureReason, FileProblem, RunOutcome, RunTrigger,
};
use jiff::{SignedDuration, Timestamp};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::{BackupRun, BackupRunError, RunProgress};
use crate::ports::file_system::FileSystem;
use crate::ports::repository::Repository;
use crate::testing::fixed_clock::FixedClock;
use crate::testing::in_memory_file_system::InMemoryFileSystem;
use crate::testing::in_memory_repository::InMemoryRepository;
use crate::testing::sequential_id_generator::SequentialIdGenerator;
use crate::use_cases::EntityKind;

/// Name of the first snapshot, taken at the fixture's start time.
const FIRST_SNAPSHOT: &str = "2026-05-12T10-00-00+0200";

fn absolute_path(unix_style_path: &str) -> AbsolutePath {
    let path = if cfg!(windows) {
        format!("C:{unix_style_path}")
    } else {
        unix_style_path.to_string()
    };
    AbsolutePath::new(path).unwrap()
}

fn relative_path(text: &str) -> RelativePath {
    RelativePath::new(text).unwrap()
}

/// Where a source file ends up inside a snapshot, which mirrors its full path.
fn mirrored(unix_style_path: &str) -> RelativePath {
    absolute_path(unix_style_path).without_root().unwrap()
}

fn at_second(second: i64) -> Timestamp {
    Timestamp::from_second(1_774_692_000 + second).unwrap()
}

type TestBackupRun = BackupRun<
    InMemoryRepository<SourceGroup>,
    InMemoryRepository<DestinationGroup>,
    InMemoryRepository<BackupPlan>,
    InMemoryRepository<ExecutionRecord>,
    InMemoryFileSystem,
    FixedClock,
    SequentialIdGenerator,
>;

struct Fixture {
    source_groups: Arc<InMemoryRepository<SourceGroup>>,
    destination_groups: Arc<InMemoryRepository<DestinationGroup>>,
    plans: Arc<InMemoryRepository<BackupPlan>>,
    history: Arc<InMemoryRepository<ExecutionRecord>>,
    file_system: Arc<InMemoryFileSystem>,
    clock: Arc<FixedClock>,
    backup_run: TestBackupRun,
}

impl Fixture {
    fn new() -> Self {
        let source_groups = Arc::new(InMemoryRepository::default());
        let destination_groups = Arc::new(InMemoryRepository::default());
        let plans = Arc::new(InMemoryRepository::default());
        let history = Arc::new(InMemoryRepository::default());
        let file_system = Arc::new(InMemoryFileSystem::default());
        let clock = Arc::new(FixedClock::new(
            "2026-05-12T10:00[Europe/Berlin]".parse().unwrap(),
        ));
        file_system.add_directory(&absolute_path("/mnt/nas"));
        file_system.add_directory(&absolute_path("/mnt/usb"));
        let backup_run = BackupRun::new(
            Arc::clone(&source_groups),
            Arc::clone(&destination_groups),
            Arc::clone(&plans),
            Arc::clone(&history),
            Arc::clone(&file_system),
            Arc::clone(&clock),
            // Ids from the generator start at 1, stored test data uses 100 and up.
            Arc::new(SequentialIdGenerator::default()),
        );
        Self {
            source_groups,
            destination_groups,
            plans,
            history,
            file_system,
            clock,
            backup_run,
        }
    }

    async fn store_plan(
        &self,
        source_folders: &[&str],
        destination_folders: &[&str],
        versions_to_keep: u8,
    ) -> BackupPlanId {
        let source_group = SourceGroup::new(
            SourceGroupId::from_uuid(Uuid::from_u128(100)),
            Name::new("Home").unwrap(),
            source_folders
                .iter()
                .map(|path| absolute_path(path))
                .collect(),
        )
        .unwrap();
        let destination_group = DestinationGroup::new(
            DestinationGroupId::from_uuid(Uuid::from_u128(200)),
            Name::new("Backups").unwrap(),
            destination_folders
                .iter()
                .map(|path| Destination::LocalFolder {
                    path: absolute_path(path),
                })
                .collect(),
        )
        .unwrap();
        let plan = BackupPlan::new(
            BackupPlanId::from_uuid(Uuid::from_u128(300)),
            Name::new("Daily").unwrap(),
            source_group.id(),
            destination_group.id(),
            None,
            RetentionPolicy::new(NonZeroU8::new(versions_to_keep).unwrap()),
        );
        self.source_groups.save(&source_group).await.unwrap();
        self.destination_groups
            .save(&destination_group)
            .await
            .unwrap();
        self.plans.save(&plan).await.unwrap();
        plan.id()
    }

    fn add_source_file(&self, path: &str, contents: &[u8], modified_second: i64) {
        self.file_system
            .add_file(&absolute_path(path), contents, at_second(modified_second));
    }

    async fn run(&self, plan_id: BackupPlanId) -> (Vec<ExecutionRecord>, Vec<RunProgress>) {
        self.run_with_stop(plan_id, CancellationToken::new()).await
    }

    async fn run_with_stop(
        &self,
        plan_id: BackupPlanId,
        stop: CancellationToken,
    ) -> (Vec<ExecutionRecord>, Vec<RunProgress>) {
        let (progress_sender, mut progress_receiver) = mpsc::unbounded_channel();
        let records = self
            .backup_run
            .run(plan_id, RunTrigger::Manual, progress_sender, stop)
            .await
            .unwrap();
        let mut progress = Vec::new();
        while let Ok(update) = progress_receiver.try_recv() {
            progress.push(update);
        }
        (records, progress)
    }

    fn plan_folder(&self, destination: &str, plan_id: BackupPlanId) -> AbsolutePath {
        absolute_path(destination)
            .join(&relative_path("lazymum"))
            .join(&relative_path(&plan_id.to_string()))
    }

    fn snapshot_file(
        &self,
        destination: &str,
        plan_id: BackupPlanId,
        snapshot: &str,
        source_path: &str,
    ) -> AbsolutePath {
        self.plan_folder(destination, plan_id)
            .join(&relative_path(snapshot))
            .join(&mirrored(source_path))
    }

    /// Puts a file into a snapshot folder directly, e.g. to simulate an unfinished run.
    fn add_snapshot_file(
        &self,
        destination: &str,
        plan_id: BackupPlanId,
        snapshot: &str,
        source_path: &str,
        contents: &[u8],
        modified_second: i64,
    ) {
        let path = self.snapshot_file(destination, plan_id, snapshot, source_path);
        self.file_system
            .add_file(&path, contents, at_second(modified_second));
    }

    /// Stores an earlier attempt on the destination that ended with `outcome`.
    async fn store_earlier_attempt(
        &self,
        id: u128,
        plan_id: BackupPlanId,
        destination: &str,
        outcome: RunOutcome,
    ) -> ExecutionRecordId {
        let mut record = ExecutionRecord::start(
            ExecutionRecordId::from_uuid(Uuid::from_u128(id)),
            plan_id,
            Destination::LocalFolder {
                path: absolute_path(destination),
            },
            RunTrigger::Manual,
            at_second(id as i64),
            None,
        );
        record
            .finish(outcome, Default::default(), at_second(id as i64 + 1))
            .unwrap();
        self.history.save(&record).await.unwrap();
        record.id()
    }

    async fn snapshot_names(&self, destination: &str, plan_id: BackupPlanId) -> Vec<String> {
        self.file_system
            .list_directory_names(&self.plan_folder(destination, plan_id))
            .await
            .unwrap_or_default()
    }
}

#[tokio::test]
async fn should_copy_source_files_into_a_new_snapshot_that_mirrors_their_paths() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/photos/beach.jpg", b"sand", 10);
    fixture.add_source_file("/home/anna/notes.txt", b"todo", 20);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;

    fixture.run(plan).await;

    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![FIRST_SNAPSHOT.to_string()],
        "one finished snapshot and no unfinished folder left"
    );
    assert_eq!(
        fixture.file_system.file_contents(&fixture.snapshot_file(
            "/mnt/nas",
            plan,
            FIRST_SNAPSHOT,
            "/home/anna/photos/beach.jpg"
        )),
        Some(b"sand".to_vec())
    );
    assert_eq!(
        fixture.file_system.file_contents(&fixture.snapshot_file(
            "/mnt/nas",
            plan,
            FIRST_SNAPSHOT,
            "/home/anna/notes.txt"
        )),
        Some(b"todo".to_vec())
    );
}

#[tokio::test]
async fn should_record_a_successful_run_with_its_statistics() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"aaa", 10);
    fixture.add_source_file("/home/anna/b.txt", b"bb", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;

    let (records, _) = fixture.run(plan).await;

    assert_eq!(records.len(), 1);
    let record = &records[0];
    assert_eq!(record.outcome(), Some(&RunOutcome::Success));
    assert_eq!(record.trigger(), RunTrigger::Manual);
    let statistics = record.statistics().unwrap();
    assert_eq!(statistics.change_counts.files_added, 2);
    assert_eq!(statistics.bytes_copied, 5);
    assert_eq!(
        fixture.history.find(record.id()).await.unwrap().as_ref(),
        Some(record),
        "the finished record is stored"
    );
}

#[tokio::test]
async fn should_hard_link_unchanged_files_from_the_previous_snapshot() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"aaa", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.run(plan).await;
    fixture.clock.advance(SignedDuration::from_hours(24));

    let (records, _) = fixture.run(plan).await;

    let second_snapshot = "2026-05-13T10-00-00+0200";
    assert!(fixture.file_system.are_hard_linked(
        &fixture.snapshot_file("/mnt/nas", plan, FIRST_SNAPSHOT, "/home/anna/a.txt"),
        &fixture.snapshot_file("/mnt/nas", plan, second_snapshot, "/home/anna/a.txt"),
    ));
    let statistics = records[0].statistics().unwrap();
    assert_eq!(statistics.change_counts.files_unchanged, 1);
    assert_eq!(statistics.bytes_copied, 0);
}

#[tokio::test]
async fn should_copy_changed_files_and_leave_out_deleted_ones() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/changed.txt", b"old", 10);
    fixture.add_source_file("/home/anna/deleted.txt", b"gone", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.run(plan).await;
    fixture.add_source_file("/home/anna/changed.txt", b"new!", 500);
    fixture
        .file_system
        .remove_file(&absolute_path("/home/anna/deleted.txt"))
        .await
        .unwrap();
    fixture.clock.advance(SignedDuration::from_hours(24));

    let (records, _) = fixture.run(plan).await;

    let second_snapshot = "2026-05-13T10-00-00+0200";
    assert_eq!(
        fixture.file_system.file_contents(&fixture.snapshot_file(
            "/mnt/nas",
            plan,
            second_snapshot,
            "/home/anna/changed.txt"
        )),
        Some(b"new!".to_vec())
    );
    assert_eq!(
        fixture.file_system.file_contents(&fixture.snapshot_file(
            "/mnt/nas",
            plan,
            second_snapshot,
            "/home/anna/deleted.txt"
        )),
        None
    );
    let counts = records[0].statistics().unwrap().change_counts;
    assert_eq!((counts.files_changed, counts.files_deleted), (1, 1));
}

#[tokio::test]
async fn should_prune_snapshots_beyond_the_versions_to_keep() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 2).await;

    for _ in 0..3 {
        fixture.run(plan).await;
        fixture.clock.advance(SignedDuration::from_hours(24));
    }

    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![
            "2026-05-13T10-00-00+0200".to_string(),
            "2026-05-14T10-00-00+0200".to_string(),
        ]
    );
}

#[tokio::test]
async fn should_not_write_anything_when_the_destination_lacks_space() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/movie.mkv", &[0; 100], 10);
    fixture.file_system.set_free_space_in_bytes(50);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;

    let (records, _) = fixture.run(plan).await;

    assert!(matches!(
        records[0].outcome(),
        Some(RunOutcome::Failed(FailureReason::InsufficientSpace(insufficient)))
            if insufficient.available_bytes == 50
    ));
    assert_eq!(
        fixture
            .file_system
            .list_directory_names(&absolute_path("/mnt/nas"))
            .await
            .unwrap(),
        Vec::<String>::new(),
        "nothing was created on the destination"
    );
}

#[tokio::test]
async fn should_back_up_the_rest_and_report_unreadable_files() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/ok.txt", b"ok", 10);
    fixture.add_source_file("/home/anna/mail.pst", b"locked", 10);
    fixture
        .file_system
        .make_unreadable(&absolute_path("/home/anna/mail.pst"));
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;

    let (records, _) = fixture.run(plan).await;

    assert_eq!(
        records[0].outcome(),
        Some(&RunOutcome::PartialFailure {
            failed_files: vec![FailedFile {
                relative_path: mirrored("/home/anna/mail.pst"),
                problem: FileProblem::PermissionDenied,
            }]
        })
    );
    assert_eq!(
        fixture.file_system.file_contents(&fixture.snapshot_file(
            "/mnt/nas",
            plan,
            FIRST_SNAPSHOT,
            "/home/anna/ok.txt"
        )),
        Some(b"ok".to_vec())
    );
}

#[tokio::test]
async fn should_report_progress_until_everything_is_copied() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/big.bin", &[1; 10_000], 10);
    fixture.add_source_file("/home/anna/small.bin", &[2; 100], 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;

    let (_, progress) = fixture.run(plan).await;

    assert!(
        progress.len() > 2,
        "progress is reported during copying, not only per file"
    );
    let last = progress.last().unwrap();
    assert_eq!(last.plan_id, plan);
    assert_eq!(last.progress.bytes_copied, 10_100);
    assert_eq!(last.progress.files_completed, 2);
    assert_eq!(last.progress.percent_complete, 100.0);
}

#[tokio::test]
async fn should_back_up_to_every_destination_of_the_group() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture
        .store_plan(&["/home/anna"], &["/mnt/nas", "/mnt/usb"], 3)
        .await;

    let (records, _) = fixture.run(plan).await;

    assert_eq!(records.len(), 2);
    for destination in ["/mnt/nas", "/mnt/usb"] {
        assert_eq!(
            fixture.snapshot_names(destination, plan).await,
            vec![FIRST_SNAPSHOT.to_string()],
            "snapshot on {destination}"
        );
    }
}

#[tokio::test]
async fn should_record_an_unreachable_destination_and_continue_with_the_others() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture
        .store_plan(&["/home/anna"], &["/mnt/missing", "/mnt/nas"], 3)
        .await;

    let (records, _) = fixture.run(plan).await;

    assert_eq!(
        records[0].outcome(),
        Some(&RunOutcome::Failed(FailureReason::DestinationUnreachable))
    );
    assert_eq!(records[1].outcome(), Some(&RunOutcome::Success));
}

#[tokio::test]
async fn should_refuse_to_run_an_unknown_plan() {
    let fixture = Fixture::new();

    let result = fixture
        .backup_run
        .run(
            BackupPlanId::from_uuid(Uuid::from_u128(999)),
            RunTrigger::Manual,
            mpsc::unbounded_channel().0,
            CancellationToken::new(),
        )
        .await;

    assert_eq!(result, Err(BackupRunError::NotFound(EntityKind::Plan)));
}

/// An unfinished snapshot started an hour before the fixture's start time.
const UNFINISHED_NAME: &str = "2026-05-12T09-00-00+0200";

fn unfinished(name: &str) -> String {
    format!("{name}.partial")
}

#[tokio::test]
async fn should_resume_an_unfinished_snapshot_under_its_original_name() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/done.txt", b"already there", 10);
    fixture.add_source_file("/home/anna/missing.txt", b"todo", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let first_attempt = fixture
        .store_earlier_attempt(50, plan, "/mnt/nas", RunOutcome::Stopped)
        .await;
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished(UNFINISHED_NAME),
        "/home/anna/done.txt",
        b"already there",
        10,
    );

    let (records, _) = fixture.run(plan).await;

    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![UNFINISHED_NAME.to_string()]
    );
    for (file, contents) in [
        ("/home/anna/done.txt", b"already there".as_slice()),
        ("/home/anna/missing.txt", b"todo".as_slice()),
    ] {
        assert_eq!(
            fixture.file_system.file_contents(&fixture.snapshot_file(
                "/mnt/nas",
                plan,
                UNFINISHED_NAME,
                file
            )),
            Some(contents.to_vec())
        );
    }
    assert_eq!(records[0].resumed_from(), Some(first_attempt));
    assert_eq!(records[0].outcome(), Some(&RunOutcome::Success));
    assert_eq!(
        records[0].statistics().unwrap().bytes_copied,
        4,
        "only the missing file was copied by this attempt"
    );
}

#[tokio::test]
async fn should_link_a_resumed_run_to_the_attempt_that_started_the_snapshot() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let first_attempt = fixture
        .store_earlier_attempt(50, plan, "/mnt/nas", RunOutcome::Stopped)
        .await;
    let mut second_attempt = ExecutionRecord::start(
        ExecutionRecordId::from_uuid(Uuid::from_u128(60)),
        plan,
        Destination::LocalFolder {
            path: absolute_path("/mnt/nas"),
        },
        RunTrigger::Manual,
        at_second(60),
        Some(first_attempt),
    );
    second_attempt
        .finish(RunOutcome::Interrupted, Default::default(), at_second(61))
        .unwrap();
    fixture.history.save(&second_attempt).await.unwrap();
    fixture.file_system.add_directory(
        &fixture
            .plan_folder("/mnt/nas", plan)
            .join(&relative_path(&unfinished(UNFINISHED_NAME))),
    );

    let (records, _) = fixture.run(plan).await;

    assert_eq!(records[0].resumed_from(), Some(first_attempt));
}

#[tokio::test]
async fn should_remove_entries_that_changed_or_vanished_on_the_source_while_stopped() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/changed.txt", b"new version", 500);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let unfinished_folder = unfinished(UNFINISHED_NAME);
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished_folder,
        "/home/anna/changed.txt",
        b"old",
        10,
    );
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished_folder,
        "/home/anna/deleted.txt",
        b"gone",
        10,
    );
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished_folder,
        "/home/anna/big.iso.lazymum-incomplete",
        b"half",
        10,
    );

    fixture.run(plan).await;

    let walked = fixture
        .file_system
        .walk(
            &fixture
                .plan_folder("/mnt/nas", plan)
                .join(&relative_path(UNFINISHED_NAME)),
        )
        .await
        .unwrap();
    let paths: Vec<_> = walked
        .files
        .iter()
        .map(|file| file.relative_path.clone())
        .collect();
    assert_eq!(paths, vec![mirrored("/home/anna/changed.txt")]);
    assert_eq!(
        fixture.file_system.file_contents(&fixture.snapshot_file(
            "/mnt/nas",
            plan,
            UNFINISHED_NAME,
            "/home/anna/changed.txt"
        )),
        Some(b"new version".to_vec())
    );
}

#[tokio::test]
async fn should_delete_unfinished_snapshots_older_than_the_latest_finished_one() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        UNFINISHED_NAME,
        "/home/anna/a.txt",
        b"a",
        10,
    );
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished("2026-05-12T08-00-00+0200"),
        "/home/anna/a.txt",
        b"a",
        10,
    );

    let (records, _) = fixture.run(plan).await;

    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![UNFINISHED_NAME.to_string(), FIRST_SNAPSHOT.to_string()]
    );
    assert_eq!(records[0].resumed_from(), None);
}

#[tokio::test]
async fn should_resume_only_the_newest_unfinished_snapshot_and_delete_the_others() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let older = unfinished("2026-05-12T08-00-00+0200");
    fixture.add_snapshot_file("/mnt/nas", plan, &older, "/home/anna/a.txt", b"a", 10);
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished(UNFINISHED_NAME),
        "/home/anna/a.txt",
        b"a",
        10,
    );

    fixture.run(plan).await;

    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![UNFINISHED_NAME.to_string()]
    );
}

#[tokio::test]
async fn should_need_space_only_for_the_rest_when_resuming() {
    let fixture = Fixture::new();
    let margin = 10 * 1024 * 1024;
    fixture.add_source_file("/home/anna/big.bin", &[1; 1000], 10);
    fixture.add_source_file("/home/anna/small.bin", &[2; 100], 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished(UNFINISHED_NAME),
        "/home/anna/big.bin",
        &[1; 1000],
        10,
    );
    fixture.file_system.set_free_space_in_bytes(margin + 100);

    let (records, _) = fixture.run(plan).await;

    assert_eq!(records[0].outcome(), Some(&RunOutcome::Success));
}

#[tokio::test]
async fn should_keep_the_unfinished_snapshot_when_even_the_rest_does_not_fit() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/done.txt", b"done", 10);
    fixture.add_source_file("/home/anna/movie.mkv", &[0; 100], 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished(UNFINISHED_NAME),
        "/home/anna/done.txt",
        b"done",
        10,
    );
    fixture.file_system.set_free_space_in_bytes(50);

    let (records, _) = fixture.run(plan).await;

    assert!(matches!(
        records[0].outcome(),
        Some(RunOutcome::Failed(FailureReason::InsufficientSpace(_)))
    ));
    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![unfinished(UNFINISHED_NAME)]
    );
    assert_eq!(
        fixture.file_system.file_contents(&fixture.snapshot_file(
            "/mnt/nas",
            plan,
            &unfinished(UNFINISHED_NAME),
            "/home/anna/done.txt"
        )),
        Some(b"done".to_vec())
    );
}

#[tokio::test]
async fn should_continue_progress_from_the_work_already_done() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.bin", &[1; 300], 10);
    fixture.add_source_file("/home/anna/b.bin", &[2; 100], 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture.add_snapshot_file(
        "/mnt/nas",
        plan,
        &unfinished(UNFINISHED_NAME),
        "/home/anna/a.bin",
        &[1; 300],
        10,
    );

    let (_, progress) = fixture.run(plan).await;

    let first = &progress.first().unwrap().progress;
    assert!(
        first.bytes_copied > 300,
        "the first update already includes the 300 bytes done before, got {first:?}"
    );
    let last = &progress.last().unwrap().progress;
    assert_eq!((last.files_completed, last.total_files), (2, 2));
    assert_eq!((last.bytes_copied, last.total_bytes), (400, 400));
}

/// A stop token that is triggered when the run starts copying the file at `source_path`.
fn stop_when_copying(fixture: &Fixture, source_path: &str) -> CancellationToken {
    let stop = CancellationToken::new();
    let trigger = stop.clone();
    let watched = absolute_path(source_path);
    fixture.file_system.run_before_copy(move |source| {
        if *source == watched {
            trigger.cancel();
        }
    });
    stop
}

#[tokio::test]
async fn should_keep_the_unfinished_snapshot_and_record_stopped_when_stopped() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"aa", 10);
    fixture.add_source_file("/home/anna/b.txt", b"bbb", 10);
    fixture.add_source_file("/home/anna/c.txt", b"cccc", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let stop = stop_when_copying(&fixture, "/home/anna/b.txt");

    let (records, _) = fixture.run_with_stop(plan, stop).await;

    assert_eq!(records[0].outcome(), Some(&RunOutcome::Stopped));
    assert_eq!(records[0].statistics().unwrap().bytes_copied, 5);
    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![unfinished(FIRST_SNAPSHOT)],
        "the unfinished snapshot is kept for the next run"
    );
    let unfinished_snapshot = unfinished(FIRST_SNAPSHOT);
    let in_unfinished = |file| {
        fixture.file_system.file_contents(&fixture.snapshot_file(
            "/mnt/nas",
            plan,
            &unfinished_snapshot,
            file,
        ))
    };
    assert_eq!(in_unfinished("/home/anna/a.txt"), Some(b"aa".to_vec()));
    assert_eq!(in_unfinished("/home/anna/b.txt"), Some(b"bbb".to_vec()));
    assert_eq!(in_unfinished("/home/anna/c.txt"), None);
}

#[tokio::test]
async fn should_continue_where_a_stopped_run_left_off() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"aa", 10);
    fixture.add_source_file("/home/anna/b.txt", b"bbb", 10);
    fixture.add_source_file("/home/anna/c.txt", b"cccc", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let stop = stop_when_copying(&fixture, "/home/anna/b.txt");
    let (stopped, _) = fixture.run_with_stop(plan, stop).await;
    fixture.file_system.run_before_copy(|_| {});
    fixture.clock.advance(SignedDuration::from_mins(5));

    let (records, _) = fixture.run(plan).await;

    assert_eq!(records[0].outcome(), Some(&RunOutcome::Success));
    assert_eq!(records[0].resumed_from(), Some(stopped[0].id()));
    assert_eq!(records[0].statistics().unwrap().bytes_copied, 4);
    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![FIRST_SNAPSHOT.to_string()]
    );
}

#[tokio::test]
async fn should_not_start_further_destinations_after_a_stop() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture
        .store_plan(&["/home/anna"], &["/mnt/nas", "/mnt/usb"], 3)
        .await;
    let stop = stop_when_copying(&fixture, "/home/anna/a.txt");

    let (records, _) = fixture.run_with_stop(plan, stop).await;

    assert_eq!(
        records.len(),
        1,
        "only the destination that was running has a record"
    );
    assert_eq!(
        fixture.snapshot_names("/mnt/usb", plan).await,
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn should_not_start_at_all_when_stopped_before_running() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let stop = CancellationToken::new();
    stop.cancel();

    let (records, _) = fixture.run_with_stop(plan, stop).await;

    assert_eq!(records, Vec::new());
    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        Vec::<String>::new()
    );
}
