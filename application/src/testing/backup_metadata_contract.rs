//! Behavior every [`BackupMetadata`] implementation must show, shared by fakes and real adapters.

use std::num::NonZeroU8;

use domain::absolute_path::AbsolutePath;
use domain::computer::Computer;
use domain::configuration::retention_policy::RetentionPolicy;
use domain::configuration::sources::SourceName;
use domain::ids::{BackupPlaceId, BackupPlanId, ComputerId};
use domain::name::Name;
use domain::relative_path::RelativePath;
use domain::snapshot::content_hash::ContentHash;
use domain::snapshot::file_metadata::{FileKind, FileMetadata, Manifest, manifest_file};
use domain::snapshot::plan_folder::marker_file;
use domain::snapshot::plan_marker::PlanMarker;
use domain::snapshot::snapshot_info::{SnapshotInfo, snapshot_info_file};
use domain::usb::marker_file::{Marker, marker_file_on};
use uuid::Uuid;

use crate::ports::backup_metadata::{BackupMetadata, BackupMetadataError, RecordedManifest};
use crate::ports::file_system::FileSystemErrorKind;

/// Gives each contract check an empty folder and a way to put foreign files in it.
pub trait BackupMetadataFixture {
    /// The implementation under test.
    type BackupMetadata: BackupMetadata;

    /// The implementation under test.
    fn backup_metadata(&self) -> &Self::BackupMetadata;

    /// An empty folder the checks work in.
    fn root(&self) -> AbsolutePath;

    /// Creates a file lazymum didn't write, creating missing folders.
    fn add_file(&self, path: &AbsolutePath, contents: &[u8]);

    /// Moves a folder with everything in it.
    fn rename(&self, from: &AbsolutePath, to: &AbsolutePath);
}

/// Runs all contract checks, each on a fresh fixture.
pub async fn check_backup_metadata_contract<F: BackupMetadataFixture>(
    create_fixture: impl Fn() -> F,
) {
    should_read_back_what_was_written(&create_fixture()).await;
    should_replace_what_was_written_before(&create_fixture()).await;
    should_fail_to_read_missing_files_as_not_found(&create_fixture()).await;
    should_reject_files_lazymum_did_not_write(&create_fixture()).await;
    should_keep_the_files_when_their_folder_is_renamed(&create_fixture()).await;
    should_tell_a_manifest_that_was_not_finished(&create_fixture()).await;
    should_start_a_manifest_over(&create_fixture()).await;
}

fn path(root: &AbsolutePath, relative: &str) -> AbsolutePath {
    root.join(&RelativePath::new(relative).expect("contract paths are valid"))
}

fn drive_marker() -> Marker {
    Marker {
        place_id: BackupPlaceId::from_uuid(Uuid::from_u128(1)),
    }
}

fn plan_marker(plan_name: &str) -> PlanMarker {
    PlanMarker {
        plan_id: BackupPlanId::from_uuid(Uuid::from_u128(2)),
        plan_name: Some(Name::new(plan_name).expect("contract names are valid")),
        retention_policy: Some(RetentionPolicy::new(NonZeroU8::new(3).expect("not zero"))),
    }
}

fn snapshot_info() -> SnapshotInfo {
    SnapshotInfo {
        computer: Computer {
            id: ComputerId::from_uuid(Uuid::from_u128(3)),
            name: Name::new("desktop").expect("contract names are valid"),
        },
        source_names: vec![
            SourceName::new("photos").expect("contract names are valid"),
            SourceName::new("Documents").expect("contract names are valid"),
        ],
    }
}

fn entry(
    relative: &str,
    size_in_bytes: u64,
    hash: Option<u8>,
) -> (FileMetadata, Option<ContentHash>) {
    let file = FileMetadata {
        relative_path: RelativePath::new(relative).expect("contract paths are valid"),
        kind: FileKind::RegularFile,
        size_in_bytes,
        last_modified_at: "2026-03-28T10:00:00.123456789Z"
            .parse()
            .expect("contract times are valid"),
    };
    (file, hash.map(|byte| ContentHash::from_bytes([byte; 32])))
}

fn link(relative: &str, target_path: &str) -> (FileMetadata, Option<ContentHash>) {
    let (file, _) = entry(relative, 4, None);
    let kind = FileKind::SymbolicLink {
        target_path: target_path.to_string(),
    };
    (FileMetadata { kind, ..file }, None)
}

fn manifest(entries: impl IntoIterator<Item = (FileMetadata, Option<ContentHash>)>) -> Manifest {
    let mut manifest = Manifest::default();
    manifest.extend(entries);
    manifest
}

/// A manifest with a hashed file, a file without hash, an odd name and a link.
fn first_entries() -> Manifest {
    manifest([
        entry("photos/beach.jpg", 9, Some(1)),
        entry("notes\tdraft\n.txt", 3, None),
    ])
}

fn later_entries() -> Manifest {
    manifest([
        link("photos/latest", "beach.jpg"),
        entry("photos/beach.jpg", 12, Some(2)),
    ])
}

fn all_entries() -> Manifest {
    manifest(
        first_entries()
            .entries()
            .chain(later_entries().entries())
            .map(|(file, hash)| (file.clone(), hash)),
    )
}

/// Writes one file of each kind below `folder`, creating the folders on the way.
async fn write_all<B: BackupMetadata>(backup_metadata: &B, folder: &AbsolutePath) {
    backup_metadata
        .write_drive_marker(folder, &drive_marker())
        .await
        .expect("writing the drive marker succeeds");
    backup_metadata
        .write_plan_marker(&path(folder, "Photos"), &plan_marker("Photos"))
        .await
        .expect("writing the plan marker succeeds");
    backup_metadata
        .write_snapshot_info(&path(folder, "Photos/snapshot"), &snapshot_info())
        .await
        .expect("writing the snapshot info succeeds");
    let snapshot_folder = path(folder, "Photos/snapshot");
    backup_metadata
        .start_manifest(&snapshot_folder, &first_entries())
        .await
        .expect("starting the manifest succeeds");
    backup_metadata
        .append_to_manifest(&snapshot_folder, &later_entries())
        .await
        .expect("appending succeeds");
    backup_metadata
        .finish_manifest(&snapshot_folder)
        .await
        .expect("finishing succeeds");
}

async fn assert_all_read_back<B: BackupMetadata>(backup_metadata: &B, folder: &AbsolutePath) {
    assert_eq!(
        backup_metadata.read_drive_marker(folder).await,
        Ok(drive_marker())
    );
    assert_eq!(
        backup_metadata
            .read_plan_marker(&path(folder, "Photos"))
            .await,
        Ok(plan_marker("Photos"))
    );
    assert_eq!(
        backup_metadata
            .read_snapshot_info(&path(folder, "Photos/snapshot"))
            .await,
        Ok(snapshot_info())
    );
    assert_eq!(
        backup_metadata
            .read_manifest(&path(folder, "Photos/snapshot"))
            .await,
        Ok(RecordedManifest {
            manifest: all_entries(),
            is_complete: true,
        })
    );
}

async fn should_read_back_what_was_written<F: BackupMetadataFixture>(fixture: &F) {
    let folder = path(&fixture.root(), "new/folder");

    write_all(fixture.backup_metadata(), &folder).await;

    assert_all_read_back(fixture.backup_metadata(), &folder).await;
}

async fn should_replace_what_was_written_before<F: BackupMetadataFixture>(fixture: &F) {
    let plan_folder = path(&fixture.root(), "Photos");
    let backup_metadata = fixture.backup_metadata();

    backup_metadata
        .write_plan_marker(&plan_folder, &plan_marker("Photos"))
        .await
        .expect("writing succeeds");
    backup_metadata
        .write_plan_marker(&plan_folder, &plan_marker("Family photos"))
        .await
        .expect("writing again succeeds");

    assert_eq!(
        backup_metadata.read_plan_marker(&plan_folder).await,
        Ok(plan_marker("Family photos"))
    );
}

fn is_not_found(error: BackupMetadataError) -> bool {
    matches!(error, BackupMetadataError::FileSystem(error) if error.kind == FileSystemErrorKind::NotFound)
}

async fn should_fail_to_read_missing_files_as_not_found<F: BackupMetadataFixture>(fixture: &F) {
    let root = fixture.root();
    let backup_metadata = fixture.backup_metadata();

    assert!(
        backup_metadata
            .read_drive_marker(&root)
            .await
            .is_err_and(is_not_found)
    );
    assert!(
        backup_metadata
            .read_plan_marker(&root)
            .await
            .is_err_and(is_not_found)
    );
    assert!(
        backup_metadata
            .read_snapshot_info(&root)
            .await
            .is_err_and(is_not_found)
    );
    assert!(
        backup_metadata
            .read_manifest(&root)
            .await
            .is_err_and(is_not_found)
    );
}

async fn should_reject_files_lazymum_did_not_write<F: BackupMetadataFixture>(fixture: &F) {
    let root = fixture.root();
    fixture.add_file(&marker_file_on(&root), b"hello");
    fixture.add_file(&marker_file(&root), b"{\"plan_id\":");
    fixture.add_file(&root.join(&snapshot_info_file()), b"");
    fixture.add_file(&root.join(&manifest_file()), b"photos/beach.jpg\n");
    let backup_metadata = fixture.backup_metadata();

    assert_eq!(
        backup_metadata.read_drive_marker(&root).await,
        Err(BackupMetadataError::NotLazymumFile)
    );
    assert_eq!(
        backup_metadata.read_plan_marker(&root).await,
        Err(BackupMetadataError::NotLazymumFile)
    );
    assert_eq!(
        backup_metadata.read_snapshot_info(&root).await,
        Err(BackupMetadataError::NotLazymumFile)
    );
    assert_eq!(
        backup_metadata.read_manifest(&root).await,
        Err(BackupMetadataError::NotLazymumFile)
    );
}

async fn should_keep_the_files_when_their_folder_is_renamed<F: BackupMetadataFixture>(fixture: &F) {
    let old_folder = path(&fixture.root(), "old");
    let new_folder = path(&fixture.root(), "new");
    write_all(fixture.backup_metadata(), &old_folder).await;

    fixture.rename(&old_folder, &new_folder);

    assert_all_read_back(fixture.backup_metadata(), &new_folder).await;
}

async fn should_tell_a_manifest_that_was_not_finished<F: BackupMetadataFixture>(fixture: &F) {
    let snapshot_folder = path(&fixture.root(), "snapshot");
    let backup_metadata = fixture.backup_metadata();

    backup_metadata
        .append_to_manifest(&snapshot_folder, &first_entries())
        .await
        .expect("appending starts the manifest");
    backup_metadata
        .append_to_manifest(&snapshot_folder, &later_entries())
        .await
        .expect("appending succeeds");

    assert_eq!(
        backup_metadata.read_manifest(&snapshot_folder).await,
        Ok(RecordedManifest {
            manifest: all_entries(),
            is_complete: false,
        })
    );
}

async fn should_start_a_manifest_over<F: BackupMetadataFixture>(fixture: &F) {
    let snapshot_folder = path(&fixture.root(), "snapshot");
    let backup_metadata = fixture.backup_metadata();
    backup_metadata
        .start_manifest(&snapshot_folder, &first_entries())
        .await
        .expect("starting succeeds");
    backup_metadata
        .finish_manifest(&snapshot_folder)
        .await
        .expect("finishing succeeds");

    backup_metadata
        .start_manifest(&snapshot_folder, &later_entries())
        .await
        .expect("starting over succeeds");

    assert_eq!(
        backup_metadata.read_manifest(&snapshot_folder).await,
        Ok(RecordedManifest {
            manifest: later_entries(),
            is_complete: false,
        })
    );
}
