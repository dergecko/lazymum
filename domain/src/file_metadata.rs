//! What is known about a file without reading its contents.

use std::collections::BTreeMap;

use jiff::{SignedDuration, Timestamp};

use crate::relative_path::RelativePath;

/// Modification times closer than this count as equal, because FAT stores them in 2 second steps.
const LAST_MODIFIED_TOLERANCE: SignedDuration = SignedDuration::from_secs(2);

/// Kind of file system entry that is backed up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileKind {
    /// A file with contents.
    RegularFile,
    /// A symbolic link, copied as a link and never followed.
    SymbolicLink {
        /// Where the link points, exactly as stored in the link.
        target_path: String,
    },
}

/// Size, kind and modification time of one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMetadata {
    /// Location inside the source folder or snapshot.
    pub relative_path: RelativePath,
    /// Regular file or symbolic link.
    pub kind: FileKind,
    /// Size of the contents.
    pub size_in_bytes: u64,
    /// When the contents last changed.
    pub last_modified_at: Timestamp,
}

impl FileMetadata {
    /// Whether this file matches its earlier version by kind, size and modification time.
    pub fn is_unchanged_since(&self, earlier_version: &FileMetadata) -> bool {
        let modification_time_difference = self
            .last_modified_at
            .duration_since(earlier_version.last_modified_at)
            .abs();
        self.kind == earlier_version.kind
            && self.size_in_bytes == earlier_version.size_in_bytes
            && modification_time_difference <= LAST_MODIFIED_TOLERANCE
    }
}

/// Files of one snapshot, looked up by relative path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Manifest {
    files: BTreeMap<RelativePath, FileMetadata>,
}

impl Manifest {
    /// Creates a manifest. A later entry for the same path replaces an earlier one.
    pub fn new(files: impl IntoIterator<Item = FileMetadata>) -> Self {
        let files = files
            .into_iter()
            .map(|file| (file.relative_path.clone(), file))
            .collect();
        Self { files }
    }

    /// The file at `relative_path`, if the snapshot contains it.
    pub fn get(&self, relative_path: &RelativePath) -> Option<&FileMetadata> {
        self.files.get(relative_path)
    }

    /// All paths in the snapshot, sorted.
    pub fn relative_paths(&self) -> impl Iterator<Item = &RelativePath> {
        self.files.keys()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_case::test_case;

    fn regular_file(size_in_bytes: u64, last_modified_at: &str) -> FileMetadata {
        FileMetadata {
            relative_path: RelativePath::new("notes.txt").unwrap(),
            kind: FileKind::RegularFile,
            size_in_bytes,
            last_modified_at: last_modified_at.parse().unwrap(),
        }
    }

    fn symbolic_link(target_path: &str) -> FileMetadata {
        FileMetadata {
            kind: FileKind::SymbolicLink {
                target_path: target_path.to_string(),
            },
            ..regular_file(0, "2026-03-28T10:00:00Z")
        }
    }

    #[test_case(regular_file(100, "2026-03-28T10:00:00Z") ; "identical")]
    #[test_case(regular_file(100, "2026-03-28T10:00:02Z") ; "modified two seconds later")]
    #[test_case(regular_file(100, "2026-03-28T09:59:58Z") ; "modified two seconds earlier")]
    fn should_treat_file_as_unchanged(current: FileMetadata) {
        let earlier_version = regular_file(100, "2026-03-28T10:00:00Z");

        assert!(current.is_unchanged_since(&earlier_version));
    }

    #[test_case(regular_file(101, "2026-03-28T10:00:00Z") ; "different size")]
    #[test_case(regular_file(100, "2026-03-28T10:00:03Z") ; "modified three seconds later")]
    #[test_case(symbolic_link("notes-backup.txt") ; "replaced by a symbolic link")]
    fn should_treat_file_as_changed(current: FileMetadata) {
        let earlier_version = regular_file(100, "2026-03-28T10:00:00Z");

        assert!(!current.is_unchanged_since(&earlier_version));
    }

    #[test]
    fn should_treat_symbolic_link_with_new_target_as_changed() {
        assert!(!symbolic_link("new.txt").is_unchanged_since(&symbolic_link("old.txt")));
    }

    #[test]
    fn should_find_file_in_manifest_by_relative_path() {
        let file = regular_file(100, "2026-03-28T10:00:00Z");
        let manifest = Manifest::new([file.clone()]);

        assert_eq!(manifest.get(&file.relative_path), Some(&file));
        assert_eq!(manifest.get(&RelativePath::new("other.txt").unwrap()), None);
    }
}
