//! Markers, snapshot infos and manifests kept as values inside the in-memory files.

use std::future::{Future, ready};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use domain::absolute_path::AbsolutePath;
use domain::snapshot::file_metadata::{Manifest, manifest_file};
use domain::snapshot::plan_folder::marker_file;
use domain::snapshot::plan_marker::PlanMarker;
use domain::snapshot::snapshot_info::{SnapshotInfo, snapshot_info_file};
use domain::usb::marker_file::{Marker, marker_file_on};
use jiff::Timestamp;

use super::{Entry, InMemoryFileSystem, State, StoredFile, error};
use crate::ports::backup_metadata::{BackupMetadata, BackupMetadataError, RecordedManifest};
use crate::ports::file_system::{FileSystemError, FileSystemErrorKind};

/// What lazymum wrote into a file.
#[derive(Debug, Clone)]
pub(super) enum Record {
    DriveMarker(Marker),
    PlanMarker(PlanMarker),
    SnapshotInfo(SnapshotInfo),
    Manifest(RecordedManifest),
}

fn snapshot_info_path(snapshot_folder: &AbsolutePath) -> AbsolutePath {
    snapshot_folder.join(&snapshot_info_file())
}

fn manifest_path(snapshot_folder: &AbsolutePath) -> AbsolutePath {
    snapshot_folder.join(&manifest_file())
}

impl InMemoryFileSystem {
    /// Marks the drive mounted at `volume`, creating missing folders.
    pub fn add_drive_marker(&self, volume: &AbsolutePath, marker: Marker) {
        let _ = self.write(&marker_file_on(volume), Record::DriveMarker(marker));
    }

    /// Marks a plan folder, creating missing folders.
    pub fn add_plan_marker(&self, plan_folder: &AbsolutePath, marker: PlanMarker) {
        let _ = self.write(&marker_file(plan_folder), Record::PlanMarker(marker));
    }

    /// Writes a snapshot's info, creating missing folders.
    pub fn add_snapshot_info(&self, snapshot_folder: &AbsolutePath, info: SnapshotInfo) {
        let _ = self.write(
            &snapshot_info_path(snapshot_folder),
            Record::SnapshotInfo(info),
        );
    }

    /// The marker of the drive mounted at `volume`, if it has one.
    pub fn drive_marker(&self, volume: &AbsolutePath) -> Option<Marker> {
        self.read(&marker_file_on(volume), drive_marker).ok()
    }

    /// The marker of a plan folder, if it has one.
    pub fn plan_marker(&self, plan_folder: &AbsolutePath) -> Option<PlanMarker> {
        self.read(&marker_file(plan_folder), plan_marker).ok()
    }

    /// Changes the manifest in `snapshot_folder`, starting from an empty unfinished one if there is none.
    fn change_manifest(
        &self,
        snapshot_folder: &AbsolutePath,
        change: impl FnOnce(&mut RecordedManifest),
    ) -> Result<(), FileSystemError> {
        let path = manifest_path(snapshot_folder);
        let mut recorded = self.read(&path, manifest).unwrap_or(RecordedManifest {
            manifest: Manifest::default(),
            is_complete: false,
        });
        change(&mut recorded);
        self.write(&path, Record::Manifest(recorded))
    }

    fn write(&self, path: &AbsolutePath, record: Record) -> Result<(), FileSystemError> {
        self.on_plugged_in_drives(&[path], |state| state.write_record(path, record))
    }

    fn read<T>(
        &self,
        path: &AbsolutePath,
        pick: fn(Record) -> Option<T>,
    ) -> Result<T, BackupMetadataError> {
        self.metadata_reads.fetch_add(1, Ordering::Relaxed);
        let record = self.on_plugged_in_drives(&[path], |state| Ok(state.read_record(path)))??;
        pick(record).ok_or(BackupMetadataError::NotLazymumFile)
    }
}

fn drive_marker(record: Record) -> Option<Marker> {
    match record {
        Record::DriveMarker(marker) => Some(marker),
        _ => None,
    }
}

fn plan_marker(record: Record) -> Option<PlanMarker> {
    match record {
        Record::PlanMarker(marker) => Some(marker),
        _ => None,
    }
}

fn snapshot_info(record: Record) -> Option<SnapshotInfo> {
    match record {
        Record::SnapshotInfo(info) => Some(info),
        _ => None,
    }
}

fn manifest(record: Record) -> Option<RecordedManifest> {
    match record {
        Record::Manifest(manifest) => Some(manifest),
        _ => None,
    }
}

impl State {
    fn write_record(&mut self, path: &AbsolutePath, record: Record) -> Result<(), FileSystemError> {
        if matches!(self.entries.get(path.as_path()), Some(Entry::Directory)) {
            return Err(error(path.as_path(), FileSystemErrorKind::AlreadyExists));
        }
        self.create_parents(path.as_path());
        let file = StoredFile {
            contents: format!("{record:?}").into_bytes(),
            last_modified_at: Timestamp::UNIX_EPOCH,
            record: Some(record),
        };
        self.entries
            .insert(path.as_path().to_path_buf(), Entry::File(Arc::new(file)));
        Ok(())
    }

    fn read_record(&self, path: &AbsolutePath) -> Result<Record, BackupMetadataError> {
        if self.unreadable_paths.contains(path.as_path()) {
            return Err(error(path.as_path(), FileSystemErrorKind::PermissionDenied).into());
        }
        match self.entries.get(path.as_path()) {
            Some(Entry::File(file)) => file
                .record
                .clone()
                .ok_or(BackupMetadataError::NotLazymumFile),
            Some(_) => Err(BackupMetadataError::NotLazymumFile),
            None => Err(error(path.as_path(), FileSystemErrorKind::NotFound).into()),
        }
    }
}

impl BackupMetadata for InMemoryFileSystem {
    fn read_drive_marker(
        &self,
        volume: &AbsolutePath,
    ) -> impl Future<Output = Result<Marker, BackupMetadataError>> + Send {
        ready(self.read(&marker_file_on(volume), drive_marker))
    }

    fn write_drive_marker(
        &self,
        volume: &AbsolutePath,
        marker: &Marker,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        ready(self.write(&marker_file_on(volume), Record::DriveMarker(*marker)))
    }

    fn read_plan_marker(
        &self,
        plan_folder: &AbsolutePath,
    ) -> impl Future<Output = Result<PlanMarker, BackupMetadataError>> + Send {
        ready(self.read(&marker_file(plan_folder), plan_marker))
    }

    fn write_plan_marker(
        &self,
        plan_folder: &AbsolutePath,
        marker: &PlanMarker,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        ready(self.write(
            &marker_file(plan_folder),
            Record::PlanMarker(marker.clone()),
        ))
    }

    fn read_snapshot_info(
        &self,
        snapshot_folder: &AbsolutePath,
    ) -> impl Future<Output = Result<SnapshotInfo, BackupMetadataError>> + Send {
        ready(self.read(&snapshot_info_path(snapshot_folder), snapshot_info))
    }

    fn write_snapshot_info(
        &self,
        snapshot_folder: &AbsolutePath,
        info: &SnapshotInfo,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        ready(self.write(
            &snapshot_info_path(snapshot_folder),
            Record::SnapshotInfo(info.clone()),
        ))
    }

    fn read_manifest(
        &self,
        snapshot_folder: &AbsolutePath,
    ) -> impl Future<Output = Result<RecordedManifest, BackupMetadataError>> + Send {
        ready(self.read(&manifest_path(snapshot_folder), manifest))
    }

    fn start_manifest(
        &self,
        snapshot_folder: &AbsolutePath,
        entries: &Manifest,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        let recorded = RecordedManifest {
            manifest: entries.clone(),
            is_complete: false,
        };
        ready(self.write(&manifest_path(snapshot_folder), Record::Manifest(recorded)))
    }

    fn append_to_manifest(
        &self,
        snapshot_folder: &AbsolutePath,
        entries: &Manifest,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        let entries = entries.entries().map(|(file, hash)| (file.clone(), hash));
        ready(self.change_manifest(snapshot_folder, |recorded| {
            recorded.manifest.extend(entries);
        }))
    }

    fn finish_manifest(
        &self,
        snapshot_folder: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        ready(self.change_manifest(snapshot_folder, |recorded| {
            recorded.is_complete = true;
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::backup_metadata_contract::{
        BackupMetadataFixture, check_backup_metadata_contract,
    };
    use crate::testing::paths::{absolute_path, at_second};

    impl BackupMetadataFixture for InMemoryFileSystem {
        type BackupMetadata = InMemoryFileSystem;

        fn backup_metadata(&self) -> &InMemoryFileSystem {
            self
        }

        fn root(&self) -> AbsolutePath {
            absolute_path("/test")
        }

        fn add_file(&self, path: &AbsolutePath, contents: &[u8]) {
            InMemoryFileSystem::add_file(self, path, contents, at_second(0));
        }

        fn rename(&self, from: &AbsolutePath, to: &AbsolutePath) {
            self.state().rename(from, to).unwrap();
        }
    }

    #[tokio::test]
    async fn should_satisfy_the_backup_metadata_contract() {
        check_backup_metadata_contract(|| {
            let file_system = InMemoryFileSystem::default();
            file_system.add_directory(&absolute_path("/test"));
            file_system
        })
        .await;
    }
}
