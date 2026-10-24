//! Identity of one completed backup version on a destination.

use jiff::Timestamp;
use jiff::tz::TimeZone;

/// Folder name layout: local time with UTC offset, e.g. `2026-10-25T02-30-00+0200`.
const FOLDER_NAME_FORMAT: &str = "%Y-%m-%dT%H-%M-%S%z";

/// A snapshot, identified by its creation time with whole-second precision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SnapshotId {
    created_at: Timestamp,
}

/// Reasons a folder name is not a snapshot.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SnapshotIdError {
    /// The name doesn't match the snapshot folder layout.
    #[error("`{0}` is not a snapshot folder name")]
    NotASnapshotFolderName(String),
}

impl SnapshotId {
    /// Creates the id, dropping sub-second precision so folder names round-trip.
    pub fn new(created_at: Timestamp) -> Self {
        // Whole seconds of a valid timestamp are always in range.
        let created_at = Timestamp::from_second(created_at.as_second()).unwrap_or(created_at);
        Self { created_at }
    }

    /// Parses a folder name written by [`SnapshotId::folder_name`].
    pub fn from_folder_name(folder_name: &str) -> Result<Self, SnapshotIdError> {
        jiff::fmt::strtime::parse(FOLDER_NAME_FORMAT, folder_name)
            .and_then(|parsed| parsed.to_timestamp())
            .map(Self::new)
            .map_err(|_| SnapshotIdError::NotASnapshotFolderName(folder_name.to_string()))
    }

    /// When the snapshot was created.
    pub fn created_at(&self) -> Timestamp {
        self.created_at
    }

    /// Folder name in the given time zone.
    pub fn folder_name(&self, time_zone: &TimeZone) -> String {
        self.created_at
            .to_zoned(time_zone.clone())
            .strftime(FOLDER_NAME_FORMAT)
            .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_case::test_case;

    fn berlin() -> TimeZone {
        TimeZone::get("Europe/Berlin").unwrap()
    }

    fn snapshot_at(text: &str) -> SnapshotId {
        SnapshotId::new(text.parse().unwrap())
    }

    #[test]
    fn should_name_folder_in_local_time_with_offset() {
        let snapshot = snapshot_at("2026-03-28T09:00:05Z");

        assert_eq!(snapshot.folder_name(&berlin()), "2026-03-28T10-00-05+0100");
    }

    #[test]
    fn should_parse_folder_name_back_to_the_same_snapshot() {
        let snapshot = snapshot_at("2026-07-01T22:15:00Z");

        let parsed = SnapshotId::from_folder_name(&snapshot.folder_name(&berlin()));

        assert_eq!(parsed, Ok(snapshot));
    }

    #[test]
    fn should_drop_sub_second_precision() {
        assert_eq!(
            snapshot_at("2026-03-28T09:00:05.999Z"),
            snapshot_at("2026-03-28T09:00:05Z")
        );
    }

    #[test]
    fn should_order_snapshots_by_creation_time_when_clocks_fall_back() {
        let first = SnapshotId::from_folder_name("2026-10-25T02-30-00+0200").unwrap();
        let second = SnapshotId::from_folder_name("2026-10-25T02-10-00+0100").unwrap();

        assert!(first < second);
    }

    #[test_case("photos" ; "unrelated folder")]
    #[test_case("2026-03-28T10-00-05+0100.partial" ; "unfinished snapshot")]
    #[test_case("2026-03-28" ; "date without time")]
    fn should_reject_folder_names_that_are_not_snapshots(folder_name: &str) {
        assert_eq!(
            SnapshotId::from_folder_name(folder_name),
            Err(SnapshotIdError::NotASnapshotFolderName(
                folder_name.to_string()
            ))
        );
    }
}
