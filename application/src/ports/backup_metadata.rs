//! The files lazymum keeps on drives and next to backups: markers, snapshot infos and manifests.

use std::future::Future;

use domain::absolute_path::AbsolutePath;
use domain::snapshot::file_metadata::Manifest;
use domain::snapshot::plan_marker::PlanMarker;
use domain::snapshot::snapshot_info::SnapshotInfo;
use domain::usb::marker_file::Marker;

use crate::ports::file_system::FileSystemError;

/// Why a file lazymum keeps could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BackupMetadataError {
    /// The file is missing or can't be read, e.g. on a drive that is still mounting.
    #[error(transparent)]
    FileSystem(#[from] FileSystemError),
    /// The file exists but wasn't written by lazymum, or is damaged.
    #[error("not a lazymum file")]
    NotLazymumFile,
    /// Written by a newer lazymum in a format this version can't read.
    #[error("format version `{0}` is not supported")]
    UnsupportedVersion(String),
}

/// A snapshot's manifest as found in its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedManifest {
    /// The entries written so far.
    pub manifest: Manifest,
    /// Whether the run finished it, so it lists every file of the snapshot and nothing else.
    pub is_complete: bool,
}

/// Reading and writing the files lazymum keeps. Writing creates missing folders and replaces the file.
pub trait BackupMetadata: Send + Sync {
    /// The marker at the root of the drive mounted at `volume`.
    fn read_drive_marker(
        &self,
        volume: &AbsolutePath,
    ) -> impl Future<Output = Result<Marker, BackupMetadataError>> + Send;

    /// Marks the drive mounted at `volume`.
    fn write_drive_marker(
        &self,
        volume: &AbsolutePath,
        marker: &Marker,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send;

    /// The marker naming the plan a plan folder belongs to.
    fn read_plan_marker(
        &self,
        plan_folder: &AbsolutePath,
    ) -> impl Future<Output = Result<PlanMarker, BackupMetadataError>> + Send;

    /// Marks a plan folder.
    fn write_plan_marker(
        &self,
        plan_folder: &AbsolutePath,
        marker: &PlanMarker,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send;

    /// Which computer made a snapshot and which sources it holds.
    fn read_snapshot_info(
        &self,
        snapshot_folder: &AbsolutePath,
    ) -> impl Future<Output = Result<SnapshotInfo, BackupMetadataError>> + Send;

    /// Records which computer makes a snapshot and which sources it holds.
    fn write_snapshot_info(
        &self,
        snapshot_folder: &AbsolutePath,
        info: &SnapshotInfo,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send;

    /// The manifest of a finished or unfinished snapshot.
    fn read_manifest(
        &self,
        snapshot_folder: &AbsolutePath,
    ) -> impl Future<Output = Result<RecordedManifest, BackupMetadataError>> + Send;

    /// Starts the manifest over with `entries`, not finished yet.
    fn start_manifest(
        &self,
        snapshot_folder: &AbsolutePath,
        entries: &Manifest,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send;

    /// Adds entries to the manifest, starting it if there is none. A later entry for a path wins.
    fn append_to_manifest(
        &self,
        snapshot_folder: &AbsolutePath,
        entries: &Manifest,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send;

    /// Marks the manifest as listing every file of the snapshot.
    fn finish_manifest(
        &self,
        snapshot_folder: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send;
}
