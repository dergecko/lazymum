//! Making a local folder hold exactly what a snapshot holds, the step that brings another computer's files here.

use crate::relative_path::RelativePath;
use crate::snapshot::change_plan::ChangeCounts;
use crate::snapshot::file_metadata::{FileKind, FileMetadata, Manifest};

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
            Some(existing) if is_restored(wanted, existing) => {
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

fn is_restored(wanted: &FileMetadata, existing: &FileMetadata) -> bool {
    match wanted.kind {
        FileKind::RegularFile => existing.is_unchanged_since(wanted),
        // Creating a link gives it the current time, so only the target counts.
        FileKind::SymbolicLink { .. } => existing.kind == wanted.kind,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{ELEVEN_O_CLOCK, TEN_O_CLOCK, regular_file, symbolic_link};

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
}
