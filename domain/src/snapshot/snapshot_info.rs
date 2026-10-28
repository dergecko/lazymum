//! The info file inside a snapshot: which computer made it and which sources it holds.

use crate::computer::Computer;
use crate::configuration::source_group::SourceName;
use crate::ids::InvalidId;
use crate::key_value_file::{key_values, line, value_of};
use crate::relative_path::RelativePath;
use crate::snapshot::single_folder;

/// Name of the info file at the top of every snapshot.
pub const SNAPSHOT_INFO_FILE_NAME: &str = ".lazymum-snapshot";

const HEADER: &str = "lazymum-snapshot";
const CURRENT_VERSION: &str = "1";

/// Contents of a snapshot's info file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotInfo {
    /// The computer that made the snapshot.
    pub computer: Computer,
    /// The sources in the snapshot, each a folder at its top.
    pub source_names: Vec<SourceName>,
}

/// Reasons a file is not a readable snapshot info file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SnapshotInfoError {
    /// The file doesn't start with the snapshot info header.
    #[error("not a lazymum snapshot info file")]
    NotASnapshotInfo,
    /// Written by a newer lazymum with a format this version can't read.
    #[error("snapshot info format version `{0}` is not supported")]
    UnsupportedVersion(String),
    /// The `computer_id` line is missing.
    #[error("snapshot info has no computer id")]
    MissingComputerId,
    /// The `computer_id` value is not an id.
    #[error(transparent)]
    InvalidComputerId(#[from] InvalidId),
}

/// Where the info file is inside a snapshot folder.
pub fn snapshot_info_file() -> RelativePath {
    single_folder(SNAPSHOT_INFO_FILE_NAME)
}

/// Whether `relative_path` inside a snapshot is its info file rather than a backed up file.
pub fn is_snapshot_info_file(relative_path: &RelativePath) -> bool {
    relative_path.as_str() == SNAPSHOT_INFO_FILE_NAME
}

impl SnapshotInfo {
    /// File contents in the current format.
    pub fn to_file_contents(&self) -> String {
        let mut contents = format!("{HEADER}\n{}", line("version", CURRENT_VERSION));
        contents.push_str(&line("computer_id", &self.computer.id.to_string()));
        contents.push_str(&line("computer_name", self.computer.name.as_str()));
        for source_name in &self.source_names {
            contents.push_str(&line("source", source_name.as_str()));
        }
        contents
    }

    /// Reads file contents tolerantly. Unreadable source names are left out.
    pub fn parse(file_contents: &str) -> Result<Self, SnapshotInfoError> {
        let pairs = key_values(file_contents, HEADER).ok_or(SnapshotInfoError::NotASnapshotInfo)?;
        let version = value_of(&pairs, "version").unwrap_or_default();
        if version != CURRENT_VERSION {
            return Err(SnapshotInfoError::UnsupportedVersion(version.to_string()));
        }
        let id = value_of(&pairs, "computer_id")
            .ok_or(SnapshotInfoError::MissingComputerId)?
            .parse()?;
        let host_name = value_of(&pairs, "computer_name");
        let source_names = pairs
            .iter()
            .filter(|(key, _)| *key == "source")
            .filter_map(|(_, value)| SourceName::new(value).ok())
            .collect();
        Ok(Self {
            computer: Computer::named_after_host(id, host_name),
            source_names,
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::ids::ComputerId;
    use crate::name::Name;

    fn info() -> SnapshotInfo {
        SnapshotInfo {
            computer: Computer {
                id: ComputerId::from_uuid(Uuid::from_u128(7)),
                name: Name::new("desktop").unwrap(),
            },
            source_names: vec![
                SourceName::new("photos").unwrap(),
                SourceName::new("Documents").unwrap(),
            ],
        }
    }

    #[test]
    fn should_write_the_computer_and_every_source() {
        assert_eq!(
            info().to_file_contents(),
            "lazymum-snapshot\nversion=1\ncomputer_id=00000000-0000-0000-0000-000000000007\n\
             computer_name=desktop\nsource=photos\nsource=Documents\n"
        );
    }

    #[test]
    fn should_read_back_what_it_writes() {
        assert_eq!(SnapshotInfo::parse(&info().to_file_contents()), Ok(info()));
    }

    #[test]
    fn should_leave_out_source_names_that_are_not_safe_folder_names() {
        let parsed = SnapshotInfo::parse(
            "lazymum-snapshot\nversion=1\ncomputer_id=00000000-0000-0000-0000-000000000007\n\
             source=../outside\nsource=photos\n",
        )
        .unwrap();

        assert_eq!(parsed.source_names, [SourceName::new("photos").unwrap()]);
        assert_eq!(parsed.computer.name.as_str(), "Computer");
    }

    #[test]
    fn should_reject_info_without_computer_id() {
        assert_eq!(
            SnapshotInfo::parse("lazymum-snapshot\nversion=1\n"),
            Err(SnapshotInfoError::MissingComputerId)
        );
    }

    #[test]
    fn should_reject_files_that_are_not_snapshot_info() {
        assert_eq!(
            SnapshotInfo::parse("lazymum-plan\nversion=1\n"),
            Err(SnapshotInfoError::NotASnapshotInfo)
        );
    }
}
