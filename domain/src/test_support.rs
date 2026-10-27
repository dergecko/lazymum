//! Builders shared by the unit tests.

use jiff::Timestamp;

use crate::absolute_path::AbsolutePath;
use crate::configuration::destination_group::Destination;
use crate::ids::BackupPlaceId;
use crate::relative_path::RelativePath;
use crate::snapshot::change_plan::{FileAction, FileChange, PlannedFile};
use crate::snapshot::file_metadata::{FileKind, FileMetadata};

pub(crate) const TEN_O_CLOCK: &str = "2026-03-28T10:00:00Z";
pub(crate) const ELEVEN_O_CLOCK: &str = "2026-03-28T11:00:00Z";

/// Builds a platform-specific absolute path from a `/`-separated one.
pub(crate) fn absolute_path(unix_style_path: &str) -> AbsolutePath {
    let path = if cfg!(windows) {
        format!("C:{unix_style_path}")
    } else {
        unix_style_path.to_string()
    };
    AbsolutePath::new(path).unwrap()
}

pub(crate) fn relative_path(text: &str) -> RelativePath {
    RelativePath::new(text).unwrap()
}

/// A timestamp the given number of seconds after a fixed point in time.
pub(crate) fn at_second(second: i64) -> Timestamp {
    Timestamp::from_second(1_774_692_000 + second).unwrap()
}

pub(crate) fn regular_file(path: &str, size_in_bytes: u64, last_modified_at: &str) -> FileMetadata {
    FileMetadata {
        relative_path: relative_path(path),
        kind: FileKind::RegularFile,
        size_in_bytes,
        last_modified_at: last_modified_at.parse().unwrap(),
    }
}

pub(crate) fn symbolic_link(path: &str, target_path: &str, last_modified_at: &str) -> FileMetadata {
    FileMetadata {
        kind: FileKind::SymbolicLink {
            target_path: target_path.to_string(),
        },
        ..regular_file(path, 0, last_modified_at)
    }
}

/// A newly added file with the given action.
pub(crate) fn planned(file: FileMetadata, action: FileAction) -> PlannedFile {
    PlannedFile {
        file,
        change: FileChange::Added,
        action,
    }
}

pub(crate) fn place_id(number: u128) -> BackupPlaceId {
    BackupPlaceId::from_uuid(uuid::Uuid::from_u128(number))
}

/// The folder `subfolder` in the backup place `place`, the place itself without one.
pub(crate) fn destination(place: u128, subfolder: Option<&str>) -> Destination {
    Destination {
        place_id: place_id(place),
        subfolder: subfolder.map(relative_path),
    }
}
