//! Decides per file what a backup run does, by comparing the source with the previous snapshot.

use std::collections::HashSet;

use crate::file_metadata::{FileKind, FileMetadata, Manifest};
use crate::relative_path::RelativePath;

/// What a destination file system can store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DestinationCapabilities {
    /// Unchanged files can be hard linked from the previous snapshot instead of copied.
    pub supports_hard_links: bool,
    /// Symbolic links can be recreated on the destination.
    pub supports_symbolic_links: bool,
    /// Largest storable file, e.g. 4 GiB minus one byte on FAT32. `None` means no limit.
    pub maximum_file_size_in_bytes: Option<u64>,
}

/// How a source file differs from the previous snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileChange {
    /// Not in the previous snapshot.
    Added,
    /// In the previous snapshot with different kind, size or modification time.
    Changed,
    /// In the previous snapshot with the same kind, size and modification time.
    Unchanged,
}

/// What the backup run does with a source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileAction {
    /// Copy the contents.
    Copy,
    /// Hard link the identical file from the previous snapshot.
    HardLinkFromPreviousSnapshot,
    /// Recreate the symbolic link.
    CreateSymbolicLink,
    /// Skip the file and report it as failed.
    CannotStore(CannotStoreReason),
}

/// Why the destination can't store a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CannotStoreReason {
    /// The file is larger than the destination allows.
    ExceedsMaximumFileSize {
        /// The destination's limit.
        maximum_file_size_in_bytes: u64,
    },
    /// The destination can't store symbolic links.
    SymbolicLinksNotSupported,
}

/// A source file with its change and the action chosen for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedFile {
    /// The source file.
    pub file: FileMetadata,
    /// How it differs from the previous snapshot.
    pub change: FileChange,
    /// What the run does with it.
    pub action: FileAction,
}

/// Everything a backup run does on one destination.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChangePlan {
    /// Source files in source order.
    pub planned_files: Vec<PlannedFile>,
    /// Files of the previous snapshot that no longer exist in the source, sorted.
    pub deleted_files: Vec<RelativePath>,
}

/// Number of files per kind of change.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChangeCounts {
    /// Files not in the previous snapshot.
    pub files_added: u64,
    /// Files that differ from the previous snapshot.
    pub files_changed: u64,
    /// Files of the previous snapshot missing from the source.
    pub files_deleted: u64,
    /// Files identical to the previous snapshot.
    pub files_unchanged: u64,
}

impl ChangePlan {
    /// Counts the files per kind of change.
    pub fn change_counts(&self) -> ChangeCounts {
        let mut counts = ChangeCounts {
            files_deleted: u64::try_from(self.deleted_files.len()).unwrap_or(u64::MAX),
            ..ChangeCounts::default()
        };
        for planned in &self.planned_files {
            match planned.change {
                FileChange::Added => counts.files_added += 1,
                FileChange::Changed => counts.files_changed += 1,
                FileChange::Unchanged => counts.files_unchanged += 1,
            }
        }
        counts
    }
}

/// Plans a backup run from the source files, the previous snapshot and the destination's capabilities.
pub fn plan_changes(
    source_files: impl IntoIterator<Item = FileMetadata>,
    previous_snapshot: &Manifest,
    destination: &DestinationCapabilities,
) -> ChangePlan {
    let planned_files: Vec<PlannedFile> = source_files
        .into_iter()
        .map(|file| {
            let change = classify_change(&file, previous_snapshot);
            let action = choose_action(&file, change, destination);
            PlannedFile {
                file,
                change,
                action,
            }
        })
        .collect();

    let source_paths: HashSet<&RelativePath> = planned_files
        .iter()
        .map(|planned| &planned.file.relative_path)
        .collect();
    let deleted_files = previous_snapshot
        .relative_paths()
        .filter(|path| !source_paths.contains(path))
        .cloned()
        .collect();

    ChangePlan {
        planned_files,
        deleted_files,
    }
}

/// Total size of the files that are copied. Links and files that can't be stored take no bytes.
pub fn bytes_to_copy(planned_files: &[PlannedFile]) -> u64 {
    planned_files
        .iter()
        .filter(|planned| planned.action == FileAction::Copy)
        .fold(0_u64, |total, planned| {
            total.saturating_add(planned.file.size_in_bytes)
        })
}

fn classify_change(file: &FileMetadata, previous_snapshot: &Manifest) -> FileChange {
    match previous_snapshot.get(&file.relative_path) {
        None => FileChange::Added,
        Some(earlier_version) if file.is_unchanged_since(earlier_version) => FileChange::Unchanged,
        Some(_) => FileChange::Changed,
    }
}

fn choose_action(
    file: &FileMetadata,
    change: FileChange,
    destination: &DestinationCapabilities,
) -> FileAction {
    match file.kind {
        FileKind::SymbolicLink { .. } if destination.supports_symbolic_links => {
            FileAction::CreateSymbolicLink
        }
        FileKind::SymbolicLink { .. } => {
            FileAction::CannotStore(CannotStoreReason::SymbolicLinksNotSupported)
        }
        FileKind::RegularFile => match destination.maximum_file_size_in_bytes {
            Some(maximum_file_size_in_bytes) if file.size_in_bytes > maximum_file_size_in_bytes => {
                FileAction::CannotStore(CannotStoreReason::ExceedsMaximumFileSize {
                    maximum_file_size_in_bytes,
                })
            }
            _ if change == FileChange::Unchanged && destination.supports_hard_links => {
                FileAction::HardLinkFromPreviousSnapshot
            }
            _ => FileAction::Copy,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_case::test_case;

    const FAT32_MAXIMUM_FILE_SIZE: u64 = 4 * 1024 * 1024 * 1024 - 1;

    fn file(path: &str, size_in_bytes: u64) -> FileMetadata {
        FileMetadata {
            relative_path: RelativePath::new(path).unwrap(),
            kind: FileKind::RegularFile,
            size_in_bytes,
            last_modified_at: "2026-03-28T10:00:00Z".parse().unwrap(),
        }
    }

    fn link(path: &str, target_path: &str) -> FileMetadata {
        FileMetadata {
            kind: FileKind::SymbolicLink {
                target_path: target_path.to_string(),
            },
            ..file(path, 0)
        }
    }

    fn full_featured() -> DestinationCapabilities {
        DestinationCapabilities {
            supports_hard_links: true,
            supports_symbolic_links: true,
            maximum_file_size_in_bytes: None,
        }
    }

    fn without_hard_links() -> DestinationCapabilities {
        DestinationCapabilities {
            supports_hard_links: false,
            ..full_featured()
        }
    }

    fn fat32() -> DestinationCapabilities {
        DestinationCapabilities {
            supports_hard_links: false,
            supports_symbolic_links: false,
            maximum_file_size_in_bytes: Some(FAT32_MAXIMUM_FILE_SIZE),
        }
    }

    fn plan_single(
        source_file: FileMetadata,
        previous_file: Option<FileMetadata>,
        destination: DestinationCapabilities,
    ) -> PlannedFile {
        let previous_snapshot = Manifest::new(previous_file);
        let plan = plan_changes([source_file], &previous_snapshot, &destination);
        plan.planned_files.into_iter().next().unwrap()
    }

    #[test_case(file("a.txt", 10), None, FileChange::Added ; "added when missing from previous snapshot")]
    #[test_case(file("a.txt", 11), Some(file("a.txt", 10)), FileChange::Changed ; "changed when size differs")]
    #[test_case(file("a.txt", 10), Some(file("a.txt", 10)), FileChange::Unchanged ; "unchanged when identical")]
    fn should_classify_change_against_previous_snapshot(
        source_file: FileMetadata,
        previous_file: Option<FileMetadata>,
        expected_change: FileChange,
    ) {
        let planned = plan_single(source_file, previous_file, full_featured());

        assert_eq!(planned.change, expected_change);
    }

    #[test_case(file("a.txt", 10), None, full_featured(), FileAction::Copy ; "copy new file")]
    #[test_case(file("a.txt", 11), Some(file("a.txt", 10)), full_featured(), FileAction::Copy ; "copy changed file")]
    #[test_case(file("a.txt", 10), Some(file("a.txt", 10)), full_featured(), FileAction::HardLinkFromPreviousSnapshot ; "hard link unchanged file")]
    #[test_case(file("a.txt", 10), Some(file("a.txt", 10)), without_hard_links(), FileAction::Copy ; "copy unchanged file when destination lacks hard links")]
    #[test_case(link("latest", "a.txt"), Some(link("latest", "a.txt")), full_featured(), FileAction::CreateSymbolicLink ; "recreate unchanged symbolic link")]
    #[test_case(link("latest", "a.txt"), None, fat32(), FileAction::CannotStore(CannotStoreReason::SymbolicLinksNotSupported) ; "cannot store symbolic link when destination lacks symbolic links")]
    #[test_case(file("movie.mkv", FAT32_MAXIMUM_FILE_SIZE + 1), None, fat32(), FileAction::CannotStore(CannotStoreReason::ExceedsMaximumFileSize { maximum_file_size_in_bytes: FAT32_MAXIMUM_FILE_SIZE }) ; "cannot store file above maximum file size")]
    #[test_case(file("movie.mkv", FAT32_MAXIMUM_FILE_SIZE), None, fat32(), FileAction::Copy ; "copy file exactly at maximum file size")]
    fn should_choose_action_for_file(
        source_file: FileMetadata,
        previous_file: Option<FileMetadata>,
        destination: DestinationCapabilities,
        expected_action: FileAction,
    ) {
        let planned = plan_single(source_file, previous_file, destination);

        assert_eq!(planned.action, expected_action);
    }

    #[test]
    fn should_list_files_missing_from_source_as_deleted_in_sorted_order() {
        let previous_snapshot =
            Manifest::new([file("c.txt", 1), file("a.txt", 1), file("b.txt", 1)]);

        let plan = plan_changes([file("b.txt", 1)], &previous_snapshot, &full_featured());

        assert_eq!(
            plan.deleted_files,
            vec![
                RelativePath::new("a.txt").unwrap(),
                RelativePath::new("c.txt").unwrap()
            ]
        );
    }

    #[test]
    fn should_keep_source_order_of_planned_files() {
        let source_files = [file("z.txt", 1), file("a.txt", 1), file("m.txt", 1)];

        let plan = plan_changes(source_files.clone(), &Manifest::default(), &full_featured());

        let planned_paths: Vec<_> = plan
            .planned_files
            .into_iter()
            .map(|planned| planned.file)
            .collect();
        assert_eq!(planned_paths, source_files);
    }

    #[test]
    fn should_sum_only_sizes_of_copied_files() {
        let planned_files = [
            PlannedFile {
                file: file("copied.txt", 10),
                change: FileChange::Added,
                action: FileAction::Copy,
            },
            PlannedFile {
                file: file("linked.txt", 20),
                change: FileChange::Unchanged,
                action: FileAction::HardLinkFromPreviousSnapshot,
            },
            PlannedFile {
                file: file("movie.mkv", 40),
                change: FileChange::Added,
                action: FileAction::CannotStore(CannotStoreReason::ExceedsMaximumFileSize {
                    maximum_file_size_in_bytes: 30,
                }),
            },
        ];

        assert_eq!(bytes_to_copy(&planned_files), 10);
    }

    #[test]
    fn should_not_overflow_when_copied_sizes_are_huge() {
        let huge = PlannedFile {
            file: file("huge.bin", u64::MAX),
            change: FileChange::Added,
            action: FileAction::Copy,
        };

        assert_eq!(bytes_to_copy(&[huge.clone(), huge]), u64::MAX);
    }

    #[test]
    fn should_count_files_per_kind_of_change() {
        let previous_snapshot = Manifest::new([
            file("unchanged.txt", 1),
            file("changed.txt", 1),
            file("deleted-1.txt", 1),
            file("deleted-2.txt", 1),
        ]);
        let source_files = [
            file("unchanged.txt", 1),
            file("changed.txt", 2),
            file("added.txt", 1),
        ];

        let plan = plan_changes(source_files, &previous_snapshot, &full_featured());

        assert_eq!(
            plan.change_counts(),
            ChangeCounts {
                files_added: 1,
                files_changed: 1,
                files_deleted: 2,
                files_unchanged: 1,
            }
        );
    }
}
