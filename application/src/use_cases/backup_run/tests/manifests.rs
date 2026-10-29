//! The manifest recorded while a snapshot is written.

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
    assert_eq!(
        recorded.manifest,
        fixture.walked_manifest(plan, FIRST_SNAPSHOT).await
    );
    assert_eq!(recorded.manifest.relative_paths().count(), 2);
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
