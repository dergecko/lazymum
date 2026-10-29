//! Bringing another computer's newest backup onto this computer.

use domain::computer::Computer;
use domain::configuration::sources::SourceName;
use domain::ids::ComputerId;
use domain::name::Name;
use domain::snapshot::snapshot_id::SnapshotId;
use domain::snapshot::snapshot_info::SnapshotInfo;

use super::*;
use domain::run::execution_record::SkipReason;

use crate::use_cases::backup_run::{SyncOutcome, WaitingSync};

/// A snapshot of this computer, an hour before the fixture's start time.
const OWN_SNAPSHOT: &str = "2026-05-12T09-00-00+0200";
/// A snapshot of the desktop, half an hour before the fixture's start time.
const DESKTOP_SNAPSHOT: &str = "2026-05-12T09-30-00+0200";

fn desktop() -> Computer {
    Computer {
        id: ComputerId::from_uuid(Uuid::from_u128(901)),
        name: Name::new("desktop").unwrap(),
    }
}

fn this_computer() -> Computer {
    Computer {
        id: test_computer_id(),
        name: Name::new("laptop").unwrap(),
    }
}

impl Fixture {
    /// Puts a finished snapshot of `computer` with the files below `/home/anna` onto the NAS.
    fn add_snapshot_by(
        &self,
        computer: Computer,
        plan_id: BackupPlanId,
        snapshot: &str,
        files: &[(&str, &[u8], i64)],
    ) {
        for (path, contents, modified_second) in files {
            self.add_snapshot_file(
                "/mnt/nas",
                plan_id,
                snapshot,
                path,
                contents,
                *modified_second,
            );
        }
        let info = SnapshotInfo {
            computer,
            source_names: vec![SourceName::new("anna").unwrap()],
        };
        self.ports.file_system.add_snapshot_info(
            &self
                .plan_folder("/mnt/nas", plan_id)
                .join(&relative_path(snapshot)),
            info,
        );
        self.mark_plan_folder("/mnt/nas", plan_id);
    }

    async fn sync(&self, plan_id: BackupPlanId) -> SyncOutcome {
        let (events, _receiver) = mpsc::unbounded_channel();
        self.backup_run
            .sync(plan_id, events, CancellationToken::new())
            .await
            .unwrap()
    }

    fn local_file(&self, path: &str) -> Option<Vec<u8>> {
        self.ports.file_system.file_contents(&absolute_path(path))
    }
}

/// A plan whose last snapshot on this computer matches `/home/anna`, and a newer one of the desktop.
async fn plan_with_newer_desktop_backup(fixture: &Fixture) -> BackupPlanId {
    fixture.add_source_file("/home/anna/notes.txt", b"old notes", 10);
    fixture.add_source_file("/home/anna/old.txt", b"deleted on the desktop", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 10).await;
    fixture.add_snapshot_by(
        this_computer(),
        plan,
        OWN_SNAPSHOT,
        &[
            ("/home/anna/notes.txt", b"old notes", 10),
            ("/home/anna/old.txt", b"deleted on the desktop", 10),
        ],
    );
    fixture.add_snapshot_by(
        desktop(),
        plan,
        DESKTOP_SNAPSHOT,
        &[
            ("/home/anna/notes.txt", b"new notes", 20),
            ("/home/anna/new.txt", b"added on the desktop", 20),
        ],
    );
    plan
}

#[tokio::test]
async fn should_bring_the_newest_backup_of_another_computer_onto_this_one() {
    let fixture = Fixture::new();
    let plan = plan_with_newer_desktop_backup(&fixture).await;

    let outcome = fixture.sync(plan).await;

    let SyncOutcome::Synced(records) = outcome else {
        panic!("not synced: {outcome:?}");
    };
    assert_eq!(
        records.len(),
        1,
        "nothing changed here, so nothing is backed up"
    );
    assert_eq!(records[0].trigger(), RunTrigger::Sync);
    assert_eq!(records[0].outcome(), Some(&RunOutcome::Success));
    assert_eq!(
        records[0].synced_snapshot(),
        SnapshotId::from_folder_name(DESKTOP_SNAPSHOT).ok()
    );
    assert_eq!(
        fixture.local_file("/home/anna/notes.txt"),
        Some(b"new notes".to_vec())
    );
    assert_eq!(
        fixture.local_file("/home/anna/new.txt"),
        Some(b"added on the desktop".to_vec())
    );
    assert_eq!(fixture.local_file("/home/anna/old.txt"), None);
    let counts = records[0].statistics().unwrap().change_counts;
    assert_eq!(
        (
            counts.files_added,
            counts.files_changed,
            counts.files_deleted
        ),
        (1, 1, 1)
    );
}

#[tokio::test]
async fn should_back_up_local_changes_before_syncing_and_the_synced_state_after() {
    let fixture = Fixture::new();
    let plan = plan_with_newer_desktop_backup(&fixture).await;
    fixture.add_source_file("/home/anna/draft.txt", b"only here", 30);

    let outcome = fixture.sync(plan).await;

    let SyncOutcome::Synced(records) = outcome else {
        panic!("not synced: {outcome:?}");
    };
    let triggers: Vec<RunTrigger> = records.iter().map(ExecutionRecord::trigger).collect();
    assert_eq!(
        triggers,
        [RunTrigger::Manual, RunTrigger::Sync, RunTrigger::Manual]
    );
    let names = fixture.snapshot_names("/mnt/nas", plan).await;
    assert_eq!(
        names,
        [
            OWN_SNAPSHOT,
            DESKTOP_SNAPSHOT,
            "2026-05-12T10-00-00+0200",
            "2026-05-12T10-00-01+0200"
        ]
    );
    assert_eq!(
        fixture
            .ports
            .file_system
            .file_contents(&fixture.snapshot_file(
                "/mnt/nas",
                plan,
                "2026-05-12T10-00-00+0200",
                "/home/anna/draft.txt"
            )),
        Some(b"only here".to_vec()),
        "the local change stays as a version"
    );
    assert_eq!(fixture.local_file("/home/anna/draft.txt"), None);
    assert_eq!(
        fixture
            .ports
            .file_system
            .file_contents(&fixture.snapshot_file(
                "/mnt/nas",
                plan,
                "2026-05-12T10-00-01+0200",
                "/home/anna/notes.txt"
            )),
        Some(b"new notes".to_vec()),
        "the newest snapshot is the synced state"
    );
}

#[tokio::test]
async fn should_be_up_to_date_when_no_other_computer_backed_up_since() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/notes.txt", b"notes", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 10).await;
    fixture.add_snapshot_by(
        desktop(),
        plan,
        "2026-05-12T08-00-00+0200",
        &[("/home/anna/notes.txt", b"older", 5)],
    );
    fixture.add_snapshot_by(
        this_computer(),
        plan,
        OWN_SNAPSHOT,
        &[("/home/anna/notes.txt", b"notes", 10)],
    );

    assert_eq!(fixture.sync(plan).await, SyncOutcome::UpToDate);
    assert_eq!(
        fixture.local_file("/home/anna/notes.txt"),
        Some(b"notes".to_vec())
    );
}

#[tokio::test]
async fn should_not_bring_the_same_snapshot_twice() {
    let fixture = Fixture::new();
    let plan = plan_with_newer_desktop_backup(&fixture).await;
    fixture.sync(plan).await;

    assert_eq!(fixture.sync(plan).await, SyncOutcome::UpToDate);
}

#[tokio::test]
async fn should_leave_a_folder_alone_that_the_other_computer_does_not_back_up() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/notes.txt", b"notes", 10);
    fixture.add_source_file("/home/music/song.mp3", b"la la", 10);
    let plan = fixture
        .store_plan(&["/home/anna", "/home/music"], &["/mnt/nas"], 10)
        .await;
    fixture.add_snapshot_by(
        desktop(),
        plan,
        DESKTOP_SNAPSHOT,
        &[("/home/anna/notes.txt", b"desktop notes", 20)],
    );

    fixture.sync(plan).await;

    assert_eq!(
        fixture.local_file("/home/music/song.mp3"),
        Some(b"la la".to_vec())
    );
    assert_eq!(
        fixture.local_file("/home/anna/notes.txt"),
        Some(b"desktop notes".to_vec())
    );
}

#[tokio::test]
async fn should_skip_a_scheduled_backup_while_a_newer_backup_of_another_computer_waits() {
    let fixture = Fixture::new();
    let plan = plan_with_newer_desktop_backup(&fixture).await;
    let (events, mut received) = mpsc::unbounded_channel();

    let records = fixture
        .backup_run
        .run(
            plan,
            RunTrigger::Schedule,
            RunScope::AllDestinations,
            events,
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert_eq!(
        records[0].outcome(),
        Some(&RunOutcome::Skipped(
            SkipReason::NewerBackupFromAnotherComputer
        ))
    );
    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        [OWN_SNAPSHOT, DESKTOP_SNAPSHOT],
        "nothing is backed up"
    );
    assert!(matches!(received.try_recv(), Ok(RunEvent::Skipped(_))));
    assert_eq!(
        fixture.ports.history.find(records[0].id()).await.unwrap(),
        Some(records[0].clone())
    );
}

#[tokio::test]
async fn should_back_up_on_request_even_while_a_sync_waits() {
    let fixture = Fixture::new();
    let plan = plan_with_newer_desktop_backup(&fixture).await;

    let (records, _) = fixture.run(plan).await;

    assert_eq!(records[0].outcome(), Some(&RunOutcome::Success));
}

#[tokio::test]
async fn should_back_up_on_schedule_again_once_synced() {
    let fixture = Fixture::new();
    let plan = plan_with_newer_desktop_backup(&fixture).await;
    fixture.sync(plan).await;
    fixture.add_source_file("/home/anna/new.txt", b"new", 40);
    let (events, _received) = mpsc::unbounded_channel();

    let records = fixture
        .backup_run
        .run(
            plan,
            RunTrigger::Schedule,
            RunScope::AllDestinations,
            events,
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert_eq!(records[0].outcome(), Some(&RunOutcome::Success));
}

#[tokio::test]
async fn should_not_offer_a_sync_of_the_files_this_computer_already_has() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/notes.txt", b"notes", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 10).await;
    let notes: &[(&str, &[u8], i64)] = &[("/home/anna/notes.txt", b"notes", 10)];
    fixture.add_snapshot_by(this_computer(), plan, OWN_SNAPSHOT, notes);
    fixture.add_snapshot_by(desktop(), plan, DESKTOP_SNAPSHOT, notes);

    let waiting = fixture.backup_run.waiting_sync(plan).await.unwrap();

    assert_eq!(waiting, None);
    assert_eq!(fixture.sync(plan).await, SyncOutcome::UpToDate);
}

#[tokio::test]
async fn should_only_check_the_plan_marker_when_looking_for_a_waiting_sync_again() {
    let fixture = Fixture::new();
    let plan = plan_with_newer_desktop_backup(&fixture).await;
    fixture.ports.file_system.add_plan_marker(
        &absolute_path("/mnt/nas/lazymum/Archive"),
        daily_marker(BackupPlanId::from_uuid(Uuid::from_u128(999))),
    );
    fixture.backup_run.waiting_sync(plan).await.unwrap();
    let reads_before = fixture.ports.file_system.metadata_reads();

    let waiting = fixture.backup_run.waiting_sync(plan).await.unwrap();

    assert!(waiting.is_some());
    assert_eq!(fixture.ports.file_system.metadata_reads() - reads_before, 1);
}

#[tokio::test]
async fn should_tell_which_computer_made_the_backup_that_waits() {
    let fixture = Fixture::new();
    let plan = plan_with_newer_desktop_backup(&fixture).await;

    let waiting = fixture.backup_run.waiting_sync(plan).await.unwrap();
    fixture.sync(plan).await;
    let after_sync = fixture.backup_run.waiting_sync(plan).await.unwrap();

    assert_eq!(
        waiting,
        Some(WaitingSync {
            computer: desktop(),
            snapshot: SnapshotId::from_folder_name(DESKTOP_SNAPSHOT).unwrap(),
        })
    );
    assert_eq!(after_sync, None);
}

#[tokio::test]
async fn should_wait_for_a_backup_another_computer_made_after_the_last_sync() {
    let fixture = Fixture::new();
    let plan = plan_with_newer_desktop_backup(&fixture).await;
    fixture.sync(plan).await;
    let newer_desktop_snapshot = "2026-05-12T11-00-00+0200";
    fixture.add_snapshot_by(
        desktop(),
        plan,
        newer_desktop_snapshot,
        &[("/home/anna/notes.txt", b"newest notes", 40)],
    );

    let waiting = fixture.backup_run.waiting_sync(plan).await.unwrap();

    assert_eq!(
        waiting,
        Some(WaitingSync {
            computer: desktop(),
            snapshot: SnapshotId::from_folder_name(newer_desktop_snapshot).unwrap(),
        })
    );
}

#[tokio::test]
async fn should_record_files_changed_on_both_computers() {
    let fixture = Fixture::new();
    let plan = plan_with_newer_desktop_backup(&fixture).await;
    fixture.add_source_file("/home/anna/notes.txt", b"my notes", 30);
    fixture.add_source_file("/home/anna/draft.txt", b"only here", 30);

    let outcome = fixture.sync(plan).await;

    let SyncOutcome::Synced(records) = outcome else {
        panic!("not synced: {outcome:?}");
    };
    let sync = records
        .iter()
        .find(|record| record.trigger() == RunTrigger::Sync)
        .unwrap();
    assert_eq!(
        sync.replaced_local_files(),
        [relative_path("anna/notes.txt")]
    );
    assert_eq!(
        fixture.local_file("/home/anna/notes.txt"),
        Some(b"new notes".to_vec())
    );
}
