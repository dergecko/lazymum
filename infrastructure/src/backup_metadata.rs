//! Markers and snapshot infos stored as small JSON files, manifests as JSON Lines.

mod manifest;

use std::future::Future;
use std::num::NonZeroU8;
use std::path::{Path, PathBuf};

use application::ports::backup_metadata::{BackupMetadata, BackupMetadataError, RecordedManifest};
use application::ports::file_system::FileSystemError;
use domain::absolute_path::AbsolutePath;
use domain::computer::Computer;
use domain::configuration::retention_policy::RetentionPolicy;
use domain::configuration::sources::SourceName;
use domain::name::Name;
use domain::snapshot::file_metadata::{Manifest, manifest_file};
use domain::snapshot::plan_folder::marker_file;
use domain::snapshot::plan_marker::PlanMarker;
use domain::snapshot::snapshot_info::{SnapshotInfo, snapshot_info_file};
use domain::usb::marker_file::{Marker, marker_file_on};
use serde_json::{Map, Value, json};

use crate::file_system::copy::incomplete_path;
use crate::file_system::errors::IoErrorAt;
use crate::file_system::{blocking, create_parent};

const DRIVE_MARKER: &str = "lazymum-drive";
const PLAN_MARKER: &str = "lazymum-plan";
const SNAPSHOT_INFO: &str = "lazymum-snapshot";
const CURRENT_VERSION: u64 = 1;

/// [`BackupMetadata`] as JSON files on the local disks, read leniently because people open them.
#[derive(Debug, Clone, Copy, Default)]
pub struct JsonBackupMetadata;

type Object = Map<String, Value>;

/// Reads the JSON object at `path` whose `format` is `format`.
fn read_object(path: &Path, format: &str) -> Result<Object, BackupMetadataError> {
    let bytes = std::fs::read(path).map_err(|error| error.at(path))?;
    let text = std::str::from_utf8(&bytes).map_err(|_| BackupMetadataError::NotLazymumFile)?;
    parse_object(text, format)
}

/// The JSON object in `text` if it has the `format` and the current version.
fn parse_object(text: &str, format: &str) -> Result<Object, BackupMetadataError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Ok(Value::Object(object)) = serde_json::from_str(text) else {
        return Err(BackupMetadataError::NotLazymumFile);
    };
    if object.get("format").and_then(Value::as_str) != Some(format) {
        return Err(BackupMetadataError::NotLazymumFile);
    }
    match object.get("version") {
        Some(version) if version.as_u64() == Some(CURRENT_VERSION) => Ok(object),
        Some(version) => Err(BackupMetadataError::UnsupportedVersion(version.to_string())),
        None => Err(BackupMetadataError::NotLazymumFile),
    }
}

/// The format and version every file starts with.
fn header(format: &str) -> Value {
    json!({ "format": format, "version": CURRENT_VERSION })
}

/// Writes `fields` with the format and version.
fn write_object(path: &Path, format: &str, fields: Value) -> Result<(), FileSystemError> {
    let mut object = header(format);
    if let (Value::Object(object), Value::Object(fields)) = (&mut object, fields) {
        object.extend(fields);
    }
    let mut text = serde_json::to_string_pretty(&object).unwrap_or_default();
    text.push('\n');
    write_atomically(path, text.as_bytes())
}

/// Writes under a temporary name first, so the file is never half written.
fn write_atomically(path: &Path, contents: &[u8]) -> Result<(), FileSystemError> {
    create_parent(path)?;
    let incomplete = incomplete_path(path);
    std::fs::write(&incomplete, contents).map_err(|error| error.at(&incomplete))?;
    std::fs::rename(&incomplete, path).map_err(|error| error.at(path))
}

fn text<'a>(object: &'a Object, key: &str) -> Option<&'a str> {
    object.get(key).and_then(Value::as_str)
}

/// The id under `key`. A file without a readable id is no lazymum file.
fn id<T: std::str::FromStr>(object: &Object, key: &str) -> Result<T, BackupMetadataError> {
    text(object, key)
        .and_then(|id| id.parse().ok())
        .ok_or(BackupMetadataError::NotLazymumFile)
}

fn drive_marker_from(object: &Object) -> Result<Marker, BackupMetadataError> {
    Ok(Marker {
        place_id: id(object, "place_id")?,
    })
}

fn plan_marker_from(object: &Object) -> Result<PlanMarker, BackupMetadataError> {
    Ok(PlanMarker {
        plan_id: id(object, "plan_id")?,
        plan_name: text(object, "plan_name").and_then(|name| Name::new(name).ok()),
        retention_policy: object
            .get("versions_to_keep")
            .and_then(Value::as_u64)
            .and_then(|count| u8::try_from(count).ok())
            .and_then(NonZeroU8::new)
            .map(RetentionPolicy::new),
    })
}

fn snapshot_info_from(object: &Object) -> Result<SnapshotInfo, BackupMetadataError> {
    let sources = object.get("sources").and_then(Value::as_array);
    Ok(SnapshotInfo {
        computer: Computer::named_after_host(
            id(object, "computer_id")?,
            text(object, "computer_name"),
        ),
        source_names: sources
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter_map(|name| SourceName::new(name).ok())
            .collect(),
    })
}

fn read<T: Send + 'static>(
    path: AbsolutePath,
    format: &'static str,
    from_object: fn(&Object) -> Result<T, BackupMetadataError>,
) -> impl Future<Output = Result<T, BackupMetadataError>> + Send {
    blocking(move || from_object(&read_object(path.as_path(), format)?))
}

fn write(
    path: AbsolutePath,
    format: &'static str,
    fields: Value,
) -> impl Future<Output = Result<(), FileSystemError>> + Send {
    let path: PathBuf = path.as_path().to_path_buf();
    blocking(move || write_object(&path, format, fields))
}

impl BackupMetadata for JsonBackupMetadata {
    fn read_drive_marker(
        &self,
        volume: &AbsolutePath,
    ) -> impl Future<Output = Result<Marker, BackupMetadataError>> + Send {
        read(marker_file_on(volume), DRIVE_MARKER, drive_marker_from)
    }

    fn write_drive_marker(
        &self,
        volume: &AbsolutePath,
        marker: &Marker,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        let fields = json!({ "place_id": marker.place_id.to_string() });
        write(marker_file_on(volume), DRIVE_MARKER, fields)
    }

    fn read_plan_marker(
        &self,
        plan_folder: &AbsolutePath,
    ) -> impl Future<Output = Result<PlanMarker, BackupMetadataError>> + Send {
        read(marker_file(plan_folder), PLAN_MARKER, plan_marker_from)
    }

    fn write_plan_marker(
        &self,
        plan_folder: &AbsolutePath,
        marker: &PlanMarker,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        let fields = json!({
            "plan_id": marker.plan_id.to_string(),
            "plan_name": marker.plan_name.as_ref().map(Name::as_str),
            "versions_to_keep": marker.retention_policy.as_ref().map(RetentionPolicy::versions_to_keep),
        });
        write(marker_file(plan_folder), PLAN_MARKER, fields)
    }

    fn read_snapshot_info(
        &self,
        snapshot_folder: &AbsolutePath,
    ) -> impl Future<Output = Result<SnapshotInfo, BackupMetadataError>> + Send {
        let path = snapshot_folder.join(&snapshot_info_file());
        read(path, SNAPSHOT_INFO, snapshot_info_from)
    }

    fn write_snapshot_info(
        &self,
        snapshot_folder: &AbsolutePath,
        info: &SnapshotInfo,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        let source_names: Vec<&str> = info.source_names.iter().map(SourceName::as_str).collect();
        let fields = json!({
            "computer_id": info.computer.id.to_string(),
            "computer_name": info.computer.name.as_str(),
            "sources": source_names,
        });
        write(
            snapshot_folder.join(&snapshot_info_file()),
            SNAPSHOT_INFO,
            fields,
        )
    }

    fn read_manifest(
        &self,
        snapshot_folder: &AbsolutePath,
    ) -> impl Future<Output = Result<RecordedManifest, BackupMetadataError>> + Send {
        let path = manifest_path(snapshot_folder);
        blocking(move || manifest::read(&path))
    }

    fn start_manifest(
        &self,
        snapshot_folder: &AbsolutePath,
        entries: &Manifest,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        let path = manifest_path(snapshot_folder);
        let entries = entries.clone();
        blocking(move || manifest::start(&path, &entries))
    }

    fn append_to_manifest(
        &self,
        snapshot_folder: &AbsolutePath,
        entries: &Manifest,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        let path = manifest_path(snapshot_folder);
        let entries = entries.clone();
        blocking(move || manifest::append_entries(&path, &entries))
    }

    fn finish_manifest(
        &self,
        snapshot_folder: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        let path = manifest_path(snapshot_folder);
        blocking(move || manifest::finish(&path))
    }
}

fn manifest_path(snapshot_folder: &AbsolutePath) -> PathBuf {
    snapshot_folder
        .join(&manifest_file())
        .as_path()
        .to_path_buf()
}

#[cfg(test)]
mod tests;
