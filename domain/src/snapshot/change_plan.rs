//! Decides per file what a backup run does, by comparing the source with the previous snapshot.

use std::collections::{HashMap, HashSet};
use std::ops::AddAssign;

use crate::relative_path::RelativePath;
use crate::snapshot::content_hash::ContentHash;
use crate::snapshot::file_metadata::{FileKind, FileMetadata, Manifest};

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
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileAction {
    /// Copy the contents.
    Copy,
    /// Hard link the identical file from the previous snapshot.
    HardLinkFromPreviousSnapshot,
    /// Hard link a file of the previous snapshot at another path, e.g. after a move, if the contents match.
    /// Otherwise copy.
    HardLinkIfSameContent {
        /// The file in the previous snapshot with the same size and time.
        existing_path: RelativePath,
        /// Its contents' hash, which the source file must have too.
        content_hash: ContentHash,
    },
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

impl AddAssign for ChangeCounts {
    fn add_assign(&mut self, other: Self) {
        self.files_added += other.files_added;
        self.files_changed += other.files_changed;
        self.files_deleted += other.files_deleted;
        self.files_unchanged += other.files_unchanged;
    }
}

impl ChangePlan {
    /// Whether the snapshot would hold the same files as the previous one.
    ///
    /// A file the destination can't store counts as no change, because it is never in a snapshot.
    pub fn changes_nothing(&self) -> bool {
        self.deleted_files.is_empty()
            && self.planned_files.iter().all(|planned| {
                planned.change == FileChange::Unchanged
                    || matches!(planned.action, FileAction::CannotStore(_))
            })
    }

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
    let moved_from = MovedFrom::index(previous_snapshot);
    let planned_files: Vec<PlannedFile> = source_files
        .into_iter()
        .map(|file| {
            let change = classify_change(&file, previous_snapshot);
            let action = choose_action(&file, change, destination, &moved_from);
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

/// Files of the previous snapshot with a known hash, by size, where an added file may have come from.
struct MovedFrom<'snapshot> {
    by_size: HashMap<u64, Vec<(&'snapshot FileMetadata, ContentHash)>>,
}

impl<'snapshot> MovedFrom<'snapshot> {
    fn index(previous_snapshot: &'snapshot Manifest) -> Self {
        let mut by_size: HashMap<u64, Vec<_>> = HashMap::new();
        for (file, content_hash) in previous_snapshot.entries() {
            if let Some(content_hash) = content_hash {
                by_size
                    .entry(file.size_in_bytes)
                    .or_default()
                    .push((file, content_hash));
            }
        }
        Self { by_size }
    }

    /// A file of the previous snapshot with the same kind, size and time as `file`.
    fn candidate(&self, file: &FileMetadata) -> Option<FileAction> {
        let (existing, content_hash) = self
            .by_size
            .get(&file.size_in_bytes)?
            .iter()
            .find(|(existing, _)| file.is_unchanged_since(existing))?;
        Some(FileAction::HardLinkIfSameContent {
            existing_path: existing.relative_path.clone(),
            content_hash: *content_hash,
        })
    }
}

/// Total size of the files that may be copied. Links and files that can't be stored take no bytes.
pub fn bytes_to_copy(planned_files: &[PlannedFile]) -> u64 {
    planned_files
        .iter()
        .filter(|planned| {
            matches!(
                planned.action,
                FileAction::Copy | FileAction::HardLinkIfSameContent { .. }
            )
        })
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
    moved_from: &MovedFrom,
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
            _ if change == FileChange::Added && destination.supports_hard_links => {
                moved_from.candidate(file).unwrap_or(FileAction::Copy)
            }
            _ => FileAction::Copy,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TEN_O_CLOCK, planned, regular_file, relative_path, symbolic_link};
    use test_case::test_case;

    const FAT32_MAXIMUM_FILE_SIZE: u64 = 4 * 1024 * 1024 * 1024 - 1;

    fn file(path: &str, size_in_bytes: u64) -> FileMetadata {
        regular_file(path, size_in_bytes, TEN_O_CLOCK)
    }

    fn link(path: &str, target_path: &str) -> FileMetadata {
        symbolic_link(path, target_path, TEN_O_CLOCK)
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

    fn moved_to_new_folder(
        previous_file: FileMetadata,
        content_hash: Option<u8>,
        destination: DestinationCapabilities,
    ) -> FileAction {
        let hashes = content_hash.map(|byte| {
            (
                previous_file.relative_path.clone(),
                ContentHash::from_bytes([byte; 32]),
            )
        });
        let previous_snapshot = Manifest::new([previous_file]).with_content_hashes(hashes);
        let plan = plan_changes([file("new/a.txt", 10)], &previous_snapshot, &destination);
        plan.planned_files[0].action.clone()
    }

    #[test]
    fn should_add_up_change_counts_per_kind() {
        let mut total = ChangeCounts {
            files_added: 1,
            files_changed: 2,
            files_deleted: 3,
            files_unchanged: 4,
        };

        total += ChangeCounts {
            files_added: 10,
            files_changed: 20,
            files_deleted: 30,
            files_unchanged: 40,
        };

        assert_eq!(
            total,
            ChangeCounts {
                files_added: 11,
                files_changed: 22,
                files_deleted: 33,
                files_unchanged: 44,
            }
        );
    }

    #[test]
    fn should_link_a_moved_file_whose_contents_are_known() {
        let action = moved_to_new_folder(file("old/a.txt", 10), Some(1), full_featured());

        assert_eq!(
            action,
            FileAction::HardLinkIfSameContent {
                existing_path: relative_path("old/a.txt"),
                content_hash: ContentHash::from_bytes([1; 32]),
            }
        );
    }

    #[test_case(file("old/a.txt", 10), None, full_featured() ; "contents not known")]
    #[test_case(file("old/a.txt", 11), Some(1), full_featured() ; "another size")]
    #[test_case(file("old/a.txt", 10), Some(1), without_hard_links() ; "no hard links")]
    fn should_copy_an_added_file_that_cannot_be_linked(
        previous_file: FileMetadata,
        content_hash: Option<u8>,
        destination: DestinationCapabilities,
    ) {
        assert_eq!(
            moved_to_new_folder(previous_file, content_hash, destination),
            FileAction::Copy
        );
    }

    #[test]
    fn should_list_files_missing_from_source_as_deleted_in_sorted_order() {
        let previous_snapshot =
            Manifest::new([file("c.txt", 1), file("a.txt", 1), file("b.txt", 1)]);

        let plan = plan_changes([file("b.txt", 1)], &previous_snapshot, &full_featured());

        assert_eq!(
            plan.deleted_files,
            vec![relative_path("a.txt"), relative_path("c.txt")]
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
            planned(file("copied.txt", 10), FileAction::Copy),
            planned(
                file("linked.txt", 20),
                FileAction::HardLinkFromPreviousSnapshot,
            ),
            planned(
                file("movie.mkv", 40),
                FileAction::CannotStore(CannotStoreReason::ExceedsMaximumFileSize {
                    maximum_file_size_in_bytes: 30,
                }),
            ),
        ];

        assert_eq!(bytes_to_copy(&planned_files), 10);
    }

    #[test]
    fn should_not_overflow_when_copied_sizes_are_huge() {
        let huge = planned(file("huge.bin", u64::MAX), FileAction::Copy);

        assert_eq!(bytes_to_copy(&[huge.clone(), huge]), u64::MAX);
    }

    #[test_case(&[file("a.txt", 1)], &[file("a.txt", 1)], true ; "every file unchanged")]
    #[test_case(&[file("a.txt", 1), file("b.txt", 1)], &[file("a.txt", 1)], false ; "a file added")]
    #[test_case(&[file("a.txt", 2)], &[file("a.txt", 1)], false ; "a file changed")]
    #[test_case(&[file("a.txt", 1)], &[file("a.txt", 1), file("b.txt", 1)], false ; "a file deleted")]
    #[test_case(&[file("a.txt", 1), file("movie.mkv", FAT32_MAXIMUM_FILE_SIZE + 1)], &[file("a.txt", 1)], true ; "a file the destination can never store")]
    fn should_tell_whether_a_plan_changes_nothing(
        source_files: &[FileMetadata],
        previous_files: &[FileMetadata],
        expected: bool,
    ) {
        let previous_snapshot = Manifest::new(previous_files.to_vec());

        let plan = plan_changes(source_files.to_vec(), &previous_snapshot, &fat32());

        assert_eq!(plan.changes_nothing(), expected);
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
