//! The info file inside a snapshot: which computer made it and which sources it holds.

use crate::computer::Computer;
use crate::configuration::sources::SourceName;
use crate::relative_path::RelativePath;
use crate::snapshot::single_folder;

/// Name of the info file at the top of every snapshot.
pub const SNAPSHOT_INFO_FILE_NAME: &str = ".lazymum-snapshot";

/// Contents of a snapshot's info file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotInfo {
    /// The computer that made the snapshot.
    pub computer: Computer,
    /// The sources in the snapshot, each a folder at its top.
    pub source_names: Vec<SourceName>,
}

/// Where the info file is inside a snapshot folder.
pub fn snapshot_info_file() -> RelativePath {
    single_folder(SNAPSHOT_INFO_FILE_NAME)
}

/// Whether `relative_path` inside a snapshot is its info file rather than a backed up file.
pub fn is_snapshot_info_file(relative_path: &RelativePath) -> bool {
    relative_path.as_str() == SNAPSHOT_INFO_FILE_NAME
}
