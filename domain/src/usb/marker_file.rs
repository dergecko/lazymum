//! The hidden file that identifies a USB drive as a backup destination.

use crate::absolute_path::AbsolutePath;
use crate::ids::BackupPlaceId;
use crate::relative_path::RelativePath;

/// Name of the marker file at the root of the drive.
pub const MARKER_FILE_NAME: &str = ".lazymum-id";

/// Contents of a marker file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Marker {
    /// The backup place this drive is.
    pub place_id: BackupPlaceId,
}

/// Where the marker file of the drive mounted at `volume` is.
pub fn marker_file_on(volume: &AbsolutePath) -> AbsolutePath {
    volume
        .join(&RelativePath::new(MARKER_FILE_NAME).expect("the marker file name is one component"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::absolute_path;

    #[test]
    fn should_keep_the_marker_at_the_root_of_the_drive() {
        assert_eq!(
            marker_file_on(&absolute_path("/media/stick")),
            absolute_path("/media/stick/.lazymum-id")
        );
    }
}
