//! Whether a backup fits on a destination, checked before anything is written.

use crate::change_plan::{ChangePlan, FileAction};

/// Smallest safety margin added on top of the copied bytes.
const MINIMUM_SAFETY_MARGIN_IN_BYTES: u64 = 10 * 1024 * 1024;
/// Safety margin as a share of the copied bytes, for block rounding and directory entries.
const SAFETY_MARGIN_PERCENT: u64 = 1;

/// Free space a backup run needs on one destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpaceRequirement {
    required_bytes: u64,
}

/// The destination doesn't have enough free space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not enough space: {required_bytes} bytes needed, {available_bytes} bytes free")]
pub struct InsufficientSpace {
    /// Bytes the run needs, including the safety margin.
    pub required_bytes: u64,
    /// Bytes free on the destination.
    pub available_bytes: u64,
}

impl SpaceRequirement {
    /// Space needed for the copied files plus a safety margin. Links take no space.
    pub fn for_plan(plan: &ChangePlan) -> Self {
        let copied_bytes = plan
            .planned_files
            .iter()
            .filter(|planned| planned.action == FileAction::Copy)
            .fold(0_u64, |total, planned| {
                total.saturating_add(planned.file.size_in_bytes)
            });
        let safety_margin = if copied_bytes == 0 {
            0
        } else {
            (copied_bytes / 100 * SAFETY_MARGIN_PERCENT).max(MINIMUM_SAFETY_MARGIN_IN_BYTES)
        };
        Self {
            required_bytes: copied_bytes.saturating_add(safety_margin),
        }
    }

    /// Bytes needed, including the safety margin.
    pub fn required_bytes(&self) -> u64 {
        self.required_bytes
    }

    /// Fails when `available_bytes` is less than the requirement.
    pub fn check(&self, available_bytes: u64) -> Result<(), InsufficientSpace> {
        if available_bytes < self.required_bytes {
            return Err(InsufficientSpace {
                required_bytes: self.required_bytes,
                available_bytes,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change_plan::{CannotStoreReason, FileChange, PlannedFile};
    use crate::file_metadata::{FileKind, FileMetadata};
    use crate::relative_path::RelativePath;
    use test_case::test_case;

    const MEBIBYTE: u64 = 1024 * 1024;
    const GIBIBYTE: u64 = 1024 * MEBIBYTE;

    fn planned(size_in_bytes: u64, action: FileAction) -> PlannedFile {
        PlannedFile {
            file: FileMetadata {
                relative_path: RelativePath::new("file.bin").unwrap(),
                kind: FileKind::RegularFile,
                size_in_bytes,
                last_modified_at: "2026-03-28T10:00:00Z".parse().unwrap(),
            },
            change: FileChange::Added,
            action,
        }
    }

    fn plan_of(planned_files: Vec<PlannedFile>) -> ChangePlan {
        ChangePlan {
            planned_files,
            deleted_files: Vec::new(),
        }
    }

    #[test]
    fn should_count_only_copied_files() {
        let plan = plan_of(vec![
            planned(100 * MEBIBYTE, FileAction::Copy),
            planned(100 * MEBIBYTE, FileAction::HardLinkFromPreviousSnapshot),
            planned(100 * MEBIBYTE, FileAction::CreateSymbolicLink),
            planned(
                100 * MEBIBYTE,
                FileAction::CannotStore(CannotStoreReason::SymbolicLinksNotSupported),
            ),
        ]);

        let required_bytes = SpaceRequirement::for_plan(&plan).required_bytes();

        assert_eq!(
            required_bytes,
            100 * MEBIBYTE + MINIMUM_SAFETY_MARGIN_IN_BYTES
        );
    }

    #[test_case(MEBIBYTE, MEBIBYTE + 10 * MEBIBYTE ; "minimum margin for small backups")]
    #[test_case(100 * GIBIBYTE, 101 * GIBIBYTE ; "one percent margin for large backups")]
    #[test_case(0, 0 ; "no margin when nothing is copied")]
    fn should_add_safety_margin(copied_bytes: u64, expected_required_bytes: u64) {
        let plan = plan_of(vec![planned(copied_bytes, FileAction::Copy)]);

        assert_eq!(
            SpaceRequirement::for_plan(&plan).required_bytes(),
            expected_required_bytes
        );
    }

    #[test]
    fn should_not_overflow_when_copied_sizes_are_huge() {
        let plan = plan_of(vec![
            planned(u64::MAX, FileAction::Copy),
            planned(u64::MAX, FileAction::Copy),
        ]);

        assert_eq!(SpaceRequirement::for_plan(&plan).required_bytes(), u64::MAX);
    }

    #[test_case(20 * MEBIBYTE ; "more space than needed")]
    #[test_case(11 * MEBIBYTE ; "exactly the needed space")]
    fn should_accept_when_destination_has_enough_space(available_bytes: u64) {
        let plan = plan_of(vec![planned(MEBIBYTE, FileAction::Copy)]);

        assert_eq!(
            SpaceRequirement::for_plan(&plan).check(available_bytes),
            Ok(())
        );
    }

    #[test]
    fn should_reject_when_destination_has_too_little_space() {
        let plan = plan_of(vec![planned(MEBIBYTE, FileAction::Copy)]);

        assert_eq!(
            SpaceRequirement::for_plan(&plan).check(11 * MEBIBYTE - 1),
            Err(InsufficientSpace {
                required_bytes: 11 * MEBIBYTE,
                available_bytes: 11 * MEBIBYTE - 1,
            })
        );
    }
}
