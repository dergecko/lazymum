//! Making a local folder hold exactly what a snapshot holds, the step that brings another computer's files here.

use crate::relative_path::RelativePath;
use crate::snapshot::change_plan::ChangeCounts;
use crate::snapshot::file_metadata::{FileMetadata, Manifest};

/// What restoring a snapshot onto a local folder does.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RestorePlan {
    /// Local entries to delete first: gone from the snapshot, or of another kind than the snapshot's entry. Sorted.
    pub entries_to_remove: Vec<RelativePath>,
    /// Snapshot entries to copy or link into the folder, sorted.
    pub files_to_restore: Vec<FileMetadata>,
    /// How the folder changes, counted like a backup counts its changes.
    pub change_counts: ChangeCounts,
}

/// Compares a snapshot with the local folder. Files that already match are left alone.
pub fn plan_restore(snapshot: &Manifest, local: &Manifest) -> RestorePlan {
    let mut plan = RestorePlan::default();
    for path in snapshot.relative_paths() {
        let wanted = snapshot
            .get(path)
            .expect("the path comes from the manifest");
        match local.get(path) {
            None => {
                plan.change_counts.files_added += 1;
                plan.files_to_restore.push(wanted.clone());
            }
            Some(existing) if existing.matches(wanted) => {
                plan.change_counts.files_unchanged += 1;
            }
            Some(existing) => {
                plan.change_counts.files_changed += 1;
                if existing.kind != wanted.kind {
                    plan.entries_to_remove.push(path.clone());
                }
                plan.files_to_restore.push(wanted.clone());
            }
        }
    }
    for path in local.relative_paths() {
        if snapshot.get(path).is_none() {
            plan.change_counts.files_deleted += 1;
            plan.entries_to_remove.push(path.clone());
        }
    }
    plan.entries_to_remove.sort();
    plan
}

impl Manifest {
    /// Whether any file was added, changed or deleted since `earlier`.
    pub fn differs_from(&self, earlier: &Manifest) -> bool {
        let counts = plan_restore(earlier, self).change_counts;
        counts.files_added + counts.files_changed + counts.files_deleted > 0
    }
}

/// Paths changed both here and on the other computer since `base`, to different results. Sorted.
///
/// A file added, changed or deleted on one side only is no conflict, and neither is the same change on both.
pub fn changed_on_both(base: &Manifest, local: &Manifest, other: &Manifest) -> Vec<RelativePath> {
    let mut paths: Vec<RelativePath> = local
        .relative_paths()
        .chain(other.relative_paths())
        .chain(base.relative_paths())
        .filter(|path| {
            !is_same(path, local, base)
                && !is_same(path, other, base)
                && !is_same(path, local, other)
        })
        .cloned()
        .collect();
    paths.sort();
    paths.dedup();
    paths
}

/// Whether both hold the same at `path`, by content when both know its hash and by metadata otherwise.
fn is_same(path: &RelativePath, first: &Manifest, second: &Manifest) -> bool {
    match (first.get(path), second.get(path)) {
        (None, None) => true,
        (Some(first_file), Some(second_file)) => {
            match (first.content_hash(path), second.content_hash(path)) {
                (Some(first_hash), Some(second_hash)) => first_hash == second_hash,
                _ => first_file.matches(second_file),
            }
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use test_case::test_case;

    use super::*;
    use crate::snapshot::content_hash::ContentHash;
    use crate::test_support::{
        ELEVEN_O_CLOCK, TEN_O_CLOCK, regular_file, relative_path, symbolic_link,
    };

    fn paths(files: &[FileMetadata]) -> Vec<&str> {
        files
            .iter()
            .map(|file| file.relative_path.as_str())
            .collect()
    }

    fn removed(plan: &RestorePlan) -> Vec<&str> {
        plan.entries_to_remove
            .iter()
            .map(RelativePath::as_str)
            .collect()
    }

    #[test]
    fn should_copy_every_file_into_an_empty_folder() {
        let snapshot = Manifest::new([
            regular_file("notes.txt", 4, TEN_O_CLOCK),
            regular_file("photos/beach.jpg", 9, TEN_O_CLOCK),
        ]);

        let plan = plan_restore(&snapshot, &Manifest::default());

        assert_eq!(
            paths(&plan.files_to_restore),
            ["notes.txt", "photos/beach.jpg"]
        );
        assert_eq!(plan.entries_to_remove, Vec::<RelativePath>::new());
        assert_eq!(plan.change_counts.files_added, 2);
    }

    #[test]
    fn should_leave_files_that_already_match_alone() {
        let snapshot = Manifest::new([regular_file("notes.txt", 4, TEN_O_CLOCK)]);
        let local = Manifest::new([regular_file("notes.txt", 4, TEN_O_CLOCK)]);

        let plan = plan_restore(&snapshot, &local);

        assert_eq!(plan.files_to_restore, Vec::new());
        assert_eq!(plan.change_counts.files_unchanged, 1);
    }

    #[test]
    fn should_replace_files_that_differ_from_the_snapshot() {
        let snapshot = Manifest::new([regular_file("notes.txt", 5, ELEVEN_O_CLOCK)]);
        let local = Manifest::new([regular_file("notes.txt", 4, TEN_O_CLOCK)]);

        let plan = plan_restore(&snapshot, &local);

        assert_eq!(paths(&plan.files_to_restore), ["notes.txt"]);
        assert_eq!(
            removed(&plan),
            Vec::<&str>::new(),
            "a copy replaces a file in place"
        );
        assert_eq!(plan.change_counts.files_changed, 1);
    }

    #[test]
    fn should_remove_local_files_the_snapshot_does_not_have() {
        let snapshot = Manifest::new([regular_file("keep.txt", 1, TEN_O_CLOCK)]);
        let local = Manifest::new([
            regular_file("keep.txt", 1, TEN_O_CLOCK),
            regular_file("old/deleted.txt", 2, TEN_O_CLOCK),
        ]);

        let plan = plan_restore(&snapshot, &local);

        assert_eq!(removed(&plan), ["old/deleted.txt"]);
        assert_eq!(plan.change_counts.files_deleted, 1);
    }

    #[test]
    fn should_remove_an_entry_of_another_kind_before_restoring() {
        let snapshot = Manifest::new([symbolic_link("current", "photos", TEN_O_CLOCK)]);
        let local = Manifest::new([regular_file("current", 3, TEN_O_CLOCK)]);

        let plan = plan_restore(&snapshot, &local);

        assert_eq!(removed(&plan), ["current"]);
        assert_eq!(paths(&plan.files_to_restore), ["current"]);
    }

    #[test]
    fn should_keep_a_link_with_the_same_target_whatever_its_time() {
        let snapshot = Manifest::new([symbolic_link("current", "photos", TEN_O_CLOCK)]);
        let local = Manifest::new([symbolic_link("current", "photos", ELEVEN_O_CLOCK)]);

        let plan = plan_restore(&snapshot, &local);

        assert_eq!(plan.files_to_restore, Vec::new());
    }

    #[test]
    fn should_leave_the_folder_equal_to_the_snapshot_once_applied() {
        let snapshot = Manifest::new([
            regular_file("same.txt", 1, TEN_O_CLOCK),
            regular_file("changed.txt", 2, ELEVEN_O_CLOCK),
            regular_file("new.txt", 3, TEN_O_CLOCK),
            symbolic_link("link", "same.txt", TEN_O_CLOCK),
        ]);
        let local = Manifest::new([
            regular_file("same.txt", 1, TEN_O_CLOCK),
            regular_file("changed.txt", 9, TEN_O_CLOCK),
            regular_file("gone.txt", 4, TEN_O_CLOCK),
            regular_file("link", 4, TEN_O_CLOCK),
        ]);

        let plan = plan_restore(&snapshot, &local);

        let mut after: Vec<FileMetadata> = local
            .relative_paths()
            .filter(|path| !plan.entries_to_remove.contains(path))
            .filter(|path| {
                !plan
                    .files_to_restore
                    .iter()
                    .any(|file| &file.relative_path == *path)
            })
            .map(|path| local.get(path).unwrap().clone())
            .chain(plan.files_to_restore.iter().cloned())
            .collect();
        after.sort_by(|first, second| first.relative_path.cmp(&second.relative_path));
        let expected: Vec<FileMetadata> = snapshot
            .relative_paths()
            .map(|path| snapshot.get(path).unwrap().clone())
            .collect();
        assert_eq!(after, expected);
        assert_eq!(
            plan_restore(&snapshot, &Manifest::new(after)).files_to_restore,
            Vec::new()
        );
        assert_eq!(removed(&plan), ["gone.txt", "link"]);
    }

    fn notes(size_in_bytes: u64, last_modified_at: &str) -> Option<FileMetadata> {
        Some(regular_file("notes.txt", size_in_bytes, last_modified_at))
    }

    fn manifest(file: Option<FileMetadata>) -> Manifest {
        Manifest::new(file)
    }

    #[test_case(notes(1, TEN_O_CLOCK), notes(2, ELEVEN_O_CLOCK), notes(1, TEN_O_CLOCK), false ; "changed here only")]
    #[test_case(notes(1, TEN_O_CLOCK), notes(1, TEN_O_CLOCK), notes(3, ELEVEN_O_CLOCK), false ; "changed there only")]
    #[test_case(notes(1, TEN_O_CLOCK), notes(2, ELEVEN_O_CLOCK), notes(3, ELEVEN_O_CLOCK), true ; "changed on both")]
    #[test_case(notes(1, TEN_O_CLOCK), notes(2, ELEVEN_O_CLOCK), notes(2, ELEVEN_O_CLOCK), false ; "the same change on both")]
    #[test_case(notes(1, TEN_O_CLOCK), None, notes(3, ELEVEN_O_CLOCK), true ; "deleted here and changed there")]
    #[test_case(notes(1, TEN_O_CLOCK), notes(2, ELEVEN_O_CLOCK), None, true ; "changed here and deleted there")]
    #[test_case(notes(1, TEN_O_CLOCK), None, None, false ; "deleted on both")]
    #[test_case(None, notes(2, TEN_O_CLOCK), notes(3, ELEVEN_O_CLOCK), true ; "added on both")]
    #[test_case(None, notes(2, TEN_O_CLOCK), None, false ; "added here only")]
    fn should_find_a_file_changed_on_both_computers(
        base: Option<FileMetadata>,
        local: Option<FileMetadata>,
        other: Option<FileMetadata>,
        is_conflict: bool,
    ) {
        let conflicts = changed_on_both(&manifest(base), &manifest(local), &manifest(other));

        let expected = if is_conflict {
            vec![relative_path("notes.txt")]
        } else {
            Vec::new()
        };
        assert_eq!(conflicts, expected);
    }

    #[test_case(notes(1, TEN_O_CLOCK), notes(1, TEN_O_CLOCK), false ; "the same file")]
    #[test_case(notes(1, TEN_O_CLOCK), notes(2, ELEVEN_O_CLOCK), true ; "a changed file")]
    #[test_case(None, notes(1, TEN_O_CLOCK), true ; "an added file")]
    #[test_case(notes(1, TEN_O_CLOCK), None, true ; "a deleted file")]
    fn should_tell_whether_a_folder_differs_from_an_earlier_state(
        earlier: Option<FileMetadata>,
        now: Option<FileMetadata>,
        expected: bool,
    ) {
        assert_eq!(manifest(now).differs_from(&manifest(earlier)), expected);
    }

    #[test]
    fn should_not_count_a_file_only_touched_on_the_other_computer_as_changed() {
        let hash = ContentHash::from_bytes([1; 32]);
        let with_hash =
            |file| manifest(file).with_content_hashes([(relative_path("notes.txt"), hash)]);
        let base = with_hash(notes(1, TEN_O_CLOCK));
        let other = with_hash(notes(1, ELEVEN_O_CLOCK));
        let local = manifest(notes(2, ELEVEN_O_CLOCK));

        assert_eq!(changed_on_both(&base, &local, &other), Vec::new());
    }

    #[test]
    fn should_list_each_file_changed_on_both_once_and_sorted() {
        let base = Manifest::new([
            regular_file("b.txt", 1, TEN_O_CLOCK),
            regular_file("a.txt", 1, TEN_O_CLOCK),
        ]);
        let local = Manifest::new([
            regular_file("b.txt", 2, ELEVEN_O_CLOCK),
            regular_file("a.txt", 2, ELEVEN_O_CLOCK),
        ]);
        let other = Manifest::new([
            regular_file("b.txt", 3, ELEVEN_O_CLOCK),
            regular_file("a.txt", 3, ELEVEN_O_CLOCK),
        ]);

        let conflicts = changed_on_both(&base, &local, &other);

        assert_eq!(conflicts, [relative_path("a.txt"), relative_path("b.txt")]);
    }
}
