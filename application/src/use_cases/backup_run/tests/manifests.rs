//! The manifest recorded while a snapshot is written.

use domain::snapshot::content_hash::ContentHash;
use domain::snapshot::file_metadata::{Manifest, is_lazymum_file};

use super::*;
use crate::ports::backup_metadata::{BackupMetadata, RecordedManifest};

impl Fixture {
    fn snapshot_folder(&self, plan_id: BackupPlanId, snapshot: &str) -> AbsolutePath {
        self.plan_folder("/mnt/nas", plan_id)
            .join(&relative_path(snapshot))
    }

    async fn recorded_manifest(&self, plan_id: BackupPlanId, snapshot: &str) -> RecordedManifest {
        let folder = self.snapshot_folder(plan_id, snapshot);
        self.ports.file_system.read_manifest(&folder).await.unwrap()
    }

    /// What a snapshot folder holds, as a walk finds it.
    async fn walked_manifest(&self, plan_id: BackupPlanId, snapshot: &str) -> Manifest {
        let folder = self.snapshot_folder(plan_id, snapshot);
        let walked = self.ports.file_system.walk(&folder).await.unwrap();
        Manifest::new(
            walked
                .files
                .into_iter()
                .filter(|file| !is_lazymum_file(&file.relative_path)),
        )
    }

    /// Gives the snapshot a manifest of what it holds, with `hash` for every file.
    async fn record_manifest(
        &self,
        plan_id: BackupPlanId,
        snapshot: &str,
        hash: ContentHash,
        is_complete: bool,
    ) {
        let walked = self.walked_manifest(plan_id, snapshot).await;
        let hashes: Vec<_> = walked
            .relative_paths()
            .map(|path| (path.clone(), hash))
            .collect();
        let folder = self.snapshot_folder(plan_id, snapshot);
        let file_system = &self.ports.file_system;
        file_system
            .start_manifest(&folder, &walked.with_content_hashes(hashes))
            .await
            .unwrap();
        if is_complete {
            file_system.finish_manifest(&folder).await.unwrap();
        }
    }
}

#[tokio::test]
async fn should_record_every_file_the_finished_snapshot_holds() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    fixture.add_source_file("/home/anna/photos/b.jpg", b"bb", 20);
    fixture.add_source_file("/home/anna/mail.pst", b"locked", 30);
    fixture
        .ports
        .file_system
        .make_unreadable(&absolute_path("/home/anna/mail.pst"));
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;

    fixture.run(plan).await;

    let recorded = fixture.recorded_manifest(plan, FIRST_SNAPSHOT).await;
    assert!(recorded.is_complete);
    let walked = fixture.walked_manifest(plan, FIRST_SNAPSHOT).await;
    assert!(recorded.manifest.files().eq(walked.files()));
    assert_eq!(walked.relative_paths().count(), 2);
    let a = recorded
        .manifest
        .content_hash(&stored_as("/home/anna/a.txt"));
    let b = recorded
        .manifest
        .content_hash(&stored_as("/home/anna/photos/b.jpg"));
    assert!(a.is_some() && b.is_some() && a != b, "copies are hashed");
}

#[tokio::test]
async fn should_leave_the_manifest_unfinished_with_the_files_done_when_stopped() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"aa", 10);
    fixture.add_source_file("/home/anna/b.txt", b"bbb", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let stop = stop_when_copying(&fixture, "/home/anna/b.txt");

    fixture.run_with_stop(plan, stop).await;

    let recorded = fixture
        .recorded_manifest(plan, &unfinished(FIRST_SNAPSHOT))
        .await;
    assert!(!recorded.is_complete);
    assert_eq!(
        recorded.manifest.relative_paths().collect::<Vec<_>>(),
        [&stored_as("/home/anna/a.txt")]
    );
}

#[tokio::test]
async fn should_keep_the_known_hash_of_a_file_linked_from_the_previous_snapshot() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let earlier = "2026-05-11T10-00-00+0200";
    fixture.add_snapshot_file("/mnt/nas", plan, earlier, "/home/anna/a.txt", b"a", 10);
    let hash = ContentHash::from_bytes([7; 32]);
    fixture.record_manifest(plan, earlier, hash, true).await;

    fixture.run(plan).await;

    let recorded = fixture.recorded_manifest(plan, FIRST_SNAPSHOT).await;
    assert_eq!(
        recorded
            .manifest
            .content_hash(&stored_as("/home/anna/a.txt")),
        Some(hash)
    );
}

#[tokio::test]
async fn should_walk_a_previous_snapshot_whose_manifest_was_not_finished() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let earlier = "2026-05-11T10-00-00+0200";
    fixture.add_snapshot_file("/mnt/nas", plan, earlier, "/home/anna/a.txt", b"a", 10);
    fixture
        .ports
        .file_system
        .start_manifest(
            &fixture.snapshot_folder(plan, earlier),
            &Manifest::default(),
        )
        .await
        .unwrap();

    fixture.run(plan).await;

    assert!(fixture.ports.file_system.are_hard_linked(
        &fixture.snapshot_file("/mnt/nas", plan, earlier, "/home/anna/a.txt"),
        &fixture.snapshot_file("/mnt/nas", plan, FIRST_SNAPSHOT, "/home/anna/a.txt"),
    ));
}

#[tokio::test]
async fn should_keep_the_hashes_an_interrupted_attempt_recorded() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    fixture.add_source_file("/home/anna/b.txt", b"b", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let interrupted = unfinished(UNFINISHED_NAME);
    fixture.add_snapshot_file("/mnt/nas", plan, &interrupted, "/home/anna/a.txt", b"a", 10);
    let hash = ContentHash::from_bytes([9; 32]);
    fixture
        .record_manifest(plan, &interrupted, hash, false)
        .await;

    fixture.run(plan).await;

    let recorded = fixture.recorded_manifest(plan, UNFINISHED_NAME).await;
    assert!(recorded.is_complete);
    assert_eq!(
        recorded
            .manifest
            .content_hash(&stored_as("/home/anna/a.txt")),
        Some(hash)
    );
    let copied = recorded
        .manifest
        .content_hash(&stored_as("/home/anna/b.txt"));
    assert!(copied.is_some_and(|copied| copied != hash));
}
