//! Continuing an unfinished snapshot instead of starting over.

use std::collections::HashSet;

use crate::relative_path::RelativePath;
use crate::snapshot::change_plan::{ChangePlan, FileAction, PlannedFile, bytes_to_copy};
use crate::snapshot::file_metadata::{FileMetadata, Manifest};

/// What is left to do for a snapshot, given what an unfinished `.partial` folder already holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResumptionPlan {
    /// Planned files the unfinished snapshot already holds, in plan order. They're skipped.
    pub already_done: Vec<PlannedFile>,
    /// Planned files still to process, in plan order.
    pub remaining_actions: Vec<PlannedFile>,
    /// Entries to delete from the unfinished snapshot before the remaining actions run, sorted.
    pub entries_to_remove: Vec<RelativePath>,
}

impl ResumptionPlan {
    /// Number of files already done.
    pub fn files_already_done(&self) -> u64 {
        u64::try_from(self.already_done.len()).unwrap_or(u64::MAX)
    }

    /// Bytes of copied files already done, matching how progress counts bytes.
    pub fn bytes_already_done(&self) -> u64 {
        bytes_to_copy(&self.already_done)
    }
}

/// Compares the planned snapshot with an unfinished one. An empty manifest means there is nothing to resume.
pub fn plan_resumption(change_plan: &ChangePlan, partial_snapshot: &Manifest) -> ResumptionPlan {
    let mut resumption = ResumptionPlan::default();
    let mut entries_to_keep = HashSet::new();
    for planned in &change_plan.planned_files {
        let existing_entry = partial_snapshot.get(&planned.file.relative_path);
        if existing_entry.is_some_and(|existing_entry| is_already_done(planned, existing_entry)) {
            entries_to_keep.insert(&planned.file.relative_path);
            resumption.already_done.push(planned.clone());
        } else {
            resumption.remaining_actions.push(planned.clone());
        }
    }
    // Everything not confirmed as done goes: outdated copies, deleted files and leftover temporary files.
    resumption.entries_to_remove = partial_snapshot
        .relative_paths()
        .filter(|path| !entries_to_keep.contains(path))
        .cloned()
        .collect();
    resumption
}

fn is_already_done(planned: &PlannedFile, existing_entry: &FileMetadata) -> bool {
    match planned.action {
        FileAction::Copy | FileAction::HardLinkFromPreviousSnapshot => {
            existing_entry.is_unchanged_since(&planned.file)
        }
        // Creating a link gives it the current time, so only the target counts.
        FileAction::CreateSymbolicLink => existing_entry.kind == planned.file.kind,
        FileAction::CannotStore(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::change_plan::CannotStoreReason;
    use crate::test_support::{
        ELEVEN_O_CLOCK, TEN_O_CLOCK, planned, regular_file, relative_path, symbolic_link,
    };

    fn change_plan(planned_files: Vec<PlannedFile>) -> ChangePlan {
        ChangePlan {
            planned_files,
            deleted_files: Vec::new(),
        }
    }

    fn paths(planned_files: &[PlannedFile]) -> Vec<&str> {
        planned_files
            .iter()
            .map(|planned| planned.file.relative_path.as_str())
            .collect()
    }

    #[test]
    fn should_leave_everything_to_do_when_there_is_no_unfinished_snapshot() {
        let plan = change_plan(vec![
            planned(regular_file("b.txt", 1, TEN_O_CLOCK), FileAction::Copy),
            planned(regular_file("a.txt", 1, TEN_O_CLOCK), FileAction::Copy),
        ]);

        let resumption = plan_resumption(&plan, &Manifest::default());

        assert_eq!(resumption.already_done, Vec::new());
        assert_eq!(paths(&resumption.remaining_actions), vec!["b.txt", "a.txt"]);
        assert_eq!(resumption.entries_to_remove, Vec::new());
    }

    #[test]
    fn should_skip_files_already_in_the_unfinished_snapshot() {
        let plan = change_plan(vec![
            planned(
                regular_file("copied.txt", 10, TEN_O_CLOCK),
                FileAction::Copy,
            ),
            planned(
                regular_file("linked.txt", 20, TEN_O_CLOCK),
                FileAction::HardLinkFromPreviousSnapshot,
            ),
            planned(
                regular_file("missing.txt", 30, TEN_O_CLOCK),
                FileAction::Copy,
            ),
        ]);
        let partial = Manifest::new([
            regular_file("copied.txt", 10, TEN_O_CLOCK),
            regular_file("linked.txt", 20, TEN_O_CLOCK),
        ]);

        let resumption = plan_resumption(&plan, &partial);

        assert_eq!(
            paths(&resumption.already_done),
            vec!["copied.txt", "linked.txt"]
        );
        assert_eq!(paths(&resumption.remaining_actions), vec!["missing.txt"]);
        assert_eq!(resumption.entries_to_remove, Vec::new());
    }

    #[test]
    fn should_redo_and_remove_file_whose_source_changed_while_stopped() {
        let plan = change_plan(vec![planned(
            regular_file("notes.txt", 12, ELEVEN_O_CLOCK),
            FileAction::Copy,
        )]);
        let partial = Manifest::new([regular_file("notes.txt", 10, TEN_O_CLOCK)]);

        let resumption = plan_resumption(&plan, &partial);

        assert_eq!(paths(&resumption.remaining_actions), vec!["notes.txt"]);
        assert_eq!(
            resumption.entries_to_remove,
            vec![relative_path("notes.txt")]
        );
    }

    #[test]
    fn should_remove_files_deleted_from_the_source_while_stopped() {
        let plan = change_plan(vec![planned(
            regular_file("kept.txt", 1, TEN_O_CLOCK),
            FileAction::Copy,
        )]);
        let partial = Manifest::new([
            regular_file("kept.txt", 1, TEN_O_CLOCK),
            regular_file("deleted.txt", 1, TEN_O_CLOCK),
        ]);

        let resumption = plan_resumption(&plan, &partial);

        assert_eq!(
            resumption.entries_to_remove,
            vec![relative_path("deleted.txt")]
        );
    }

    #[test]
    fn should_remove_leftover_temporary_file_of_an_interrupted_copy() {
        let plan = change_plan(vec![planned(
            regular_file("movie.mkv", 900, TEN_O_CLOCK),
            FileAction::Copy,
        )]);
        let partial = Manifest::new([regular_file(
            "movie.mkv.lazymum-incomplete",
            300,
            ELEVEN_O_CLOCK,
        )]);

        let resumption = plan_resumption(&plan, &partial);

        assert_eq!(paths(&resumption.remaining_actions), vec!["movie.mkv"]);
        assert_eq!(
            resumption.entries_to_remove,
            vec![relative_path("movie.mkv.lazymum-incomplete")]
        );
    }

    #[test]
    fn should_skip_symbolic_link_with_the_same_target_whatever_its_time() {
        let plan = change_plan(vec![planned(
            symbolic_link("latest", "a.txt", TEN_O_CLOCK),
            FileAction::CreateSymbolicLink,
        )]);
        let partial = Manifest::new([symbolic_link("latest", "a.txt", ELEVEN_O_CLOCK)]);

        let resumption = plan_resumption(&plan, &partial);

        assert_eq!(paths(&resumption.already_done), vec!["latest"]);
        assert_eq!(resumption.entries_to_remove, Vec::new());
    }

    #[test]
    fn should_redo_symbolic_link_whose_target_changed() {
        let plan = change_plan(vec![planned(
            symbolic_link("latest", "b.txt", TEN_O_CLOCK),
            FileAction::CreateSymbolicLink,
        )]);
        let partial = Manifest::new([symbolic_link("latest", "a.txt", TEN_O_CLOCK)]);

        let resumption = plan_resumption(&plan, &partial);

        assert_eq!(paths(&resumption.remaining_actions), vec!["latest"]);
        assert_eq!(resumption.entries_to_remove, vec![relative_path("latest")]);
    }

    #[test]
    fn should_remove_entry_of_a_file_that_cannot_be_stored_and_report_it_again() {
        let cannot_store = FileAction::CannotStore(CannotStoreReason::SymbolicLinksNotSupported);
        let plan = change_plan(vec![planned(
            symbolic_link("latest", "a.txt", TEN_O_CLOCK),
            cannot_store,
        )]);
        let partial = Manifest::new([symbolic_link("latest", "a.txt", TEN_O_CLOCK)]);

        let resumption = plan_resumption(&plan, &partial);

        assert_eq!(paths(&resumption.remaining_actions), vec!["latest"]);
        assert_eq!(resumption.entries_to_remove, vec![relative_path("latest")]);
    }

    #[test]
    fn should_count_files_and_copied_bytes_already_done() {
        let plan = change_plan(vec![
            planned(
                regular_file("copied.txt", 10, TEN_O_CLOCK),
                FileAction::Copy,
            ),
            planned(
                regular_file("linked.txt", 20, TEN_O_CLOCK),
                FileAction::HardLinkFromPreviousSnapshot,
            ),
            planned(
                regular_file("missing.txt", 30, TEN_O_CLOCK),
                FileAction::Copy,
            ),
        ]);
        let partial = Manifest::new([
            regular_file("copied.txt", 10, TEN_O_CLOCK),
            regular_file("linked.txt", 20, TEN_O_CLOCK),
        ]);

        let resumption = plan_resumption(&plan, &partial);

        assert_eq!(resumption.files_already_done(), 2);
        assert_eq!(resumption.bytes_already_done(), 10);
    }
}
