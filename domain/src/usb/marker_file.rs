//! The hidden file that identifies a USB drive as a backup destination.

use crate::absolute_path::AbsolutePath;
use crate::ids::{BackupPlaceId, InvalidId};
use crate::relative_path::RelativePath;

/// Name of the marker file at the root of the drive.
pub const MARKER_FILE_NAME: &str = ".lazymum-id";

const HEADER: &str = "lazymum-device-marker";
const CURRENT_VERSION: &str = "1";

/// Contents of a marker file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Marker {
    /// The backup place this drive is.
    pub place_id: BackupPlaceId,
}

/// Reasons a file is not a readable marker.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MarkerError {
    /// The file doesn't start with the marker header.
    #[error("not a lazymum marker file")]
    NotAMarkerFile,
    /// Written by a newer lazymum with a format this version can't read.
    #[error("marker format version `{0}` is not supported")]
    UnsupportedVersion(String),
    /// The `device_id` line is missing.
    #[error("marker file has no device id")]
    MissingDeviceId,
    /// The `device_id` value is not an id.
    #[error(transparent)]
    InvalidDeviceId(#[from] InvalidId),
}

/// Where the marker file of the drive mounted at `volume` is.
pub fn marker_file_on(volume: &AbsolutePath) -> AbsolutePath {
    volume
        .join(&RelativePath::new(MARKER_FILE_NAME).expect("the marker file name is one component"))
}

impl Marker {
    /// File contents in the current format.
    pub fn to_file_contents(&self) -> String {
        format!(
            "{HEADER}\nversion={CURRENT_VERSION}\ndevice_id={}\n",
            self.place_id
        )
    }

    /// Reads file contents, ignoring blank lines, unknown keys, a byte order mark and Windows line endings.
    pub fn parse(file_contents: &str) -> Result<Self, MarkerError> {
        let file_contents = file_contents
            .strip_prefix('\u{feff}')
            .unwrap_or(file_contents);
        let mut lines = file_contents
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty());
        if lines.next() != Some(HEADER) {
            return Err(MarkerError::NotAMarkerFile);
        }

        let mut version = "";
        let mut place_id = None;
        for (key, value) in lines.filter_map(|line| line.split_once('=')) {
            match key.trim() {
                "version" => version = value.trim(),
                "device_id" => place_id = Some(value.trim()),
                _ => {}
            }
        }
        if version != CURRENT_VERSION {
            return Err(MarkerError::UnsupportedVersion(version.to_string()));
        }
        let place_id = place_id.ok_or(MarkerError::MissingDeviceId)?.parse()?;
        Ok(Self { place_id })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_case::test_case;

    const DEVICE_ID: &str = "67e55044-10b1-426f-9247-bb680e5fe0c8";

    #[test]
    fn should_keep_the_marker_at_the_root_of_the_drive() {
        assert_eq!(
            marker_file_on(&crate::test_support::absolute_path("/media/stick")),
            crate::test_support::absolute_path("/media/stick/.lazymum-id")
        );
    }

    fn marker() -> Marker {
        Marker {
            place_id: DEVICE_ID.parse().unwrap(),
        }
    }

    #[test]
    fn should_write_header_version_and_device_id() {
        assert_eq!(
            marker().to_file_contents(),
            format!("lazymum-device-marker\nversion=1\ndevice_id={DEVICE_ID}\n")
        );
    }

    #[test]
    fn should_read_back_what_it_writes() {
        assert_eq!(Marker::parse(&marker().to_file_contents()), Ok(marker()));
    }

    #[test_case("lazymum-device-marker\r\nversion=1\r\ndevice_id=67e55044-10b1-426f-9247-bb680e5fe0c8\r\n" ; "windows line endings")]
    #[test_case("\u{feff}lazymum-device-marker\nversion=1\ndevice_id=67e55044-10b1-426f-9247-bb680e5fe0c8" ; "byte order mark and no final newline")]
    #[test_case("\nlazymum-device-marker\n\nversion=1\ncreated_by=lazymum 0.2\ndevice_id=67e55044-10b1-426f-9247-bb680e5fe0c8\n" ; "blank lines and unknown keys")]
    #[test_case("lazymum-device-marker\nversion = 1\ndevice_id = 67e55044-10b1-426f-9247-bb680e5fe0c8\n" ; "spaces around equals signs")]
    fn should_read_marker_tolerantly(file_contents: &str) {
        assert_eq!(Marker::parse(file_contents), Ok(marker()));
    }

    #[test_case("" ; "empty file")]
    #[test_case("some-other-tool\nversion=1\n" ; "different header")]
    fn should_reject_files_that_are_not_markers(file_contents: &str) {
        assert_eq!(
            Marker::parse(file_contents),
            Err(MarkerError::NotAMarkerFile)
        );
    }

    #[test_case("lazymum-device-marker\nversion=2\ndevice_id=67e55044-10b1-426f-9247-bb680e5fe0c8\n", "2" ; "newer version")]
    #[test_case("lazymum-device-marker\ndevice_id=67e55044-10b1-426f-9247-bb680e5fe0c8\n", "" ; "missing version")]
    fn should_reject_unsupported_version(file_contents: &str, expected_version: &str) {
        assert_eq!(
            Marker::parse(file_contents),
            Err(MarkerError::UnsupportedVersion(
                expected_version.to_string()
            ))
        );
    }

    #[test]
    fn should_reject_marker_without_device_id() {
        assert_eq!(
            Marker::parse("lazymum-device-marker\nversion=1\n"),
            Err(MarkerError::MissingDeviceId)
        );
    }

    #[test]
    fn should_reject_invalid_device_id() {
        assert_eq!(
            Marker::parse("lazymum-device-marker\nversion=1\ndevice_id=garbage\n"),
            Err(MarkerError::InvalidDeviceId(InvalidId(
                "garbage".to_string()
            )))
        );
    }
}
