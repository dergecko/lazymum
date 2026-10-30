//! How many backup versions a plan keeps on each destination.

use std::num::NonZeroU8;

use crate::snapshot::snapshot_id::SnapshotId;

/// Versions a new plan keeps unless the user chooses otherwise.
pub const DEFAULT_VERSIONS_TO_KEEP: u8 = 3;

/// Most versions a plan may keep, so a destination doesn't fill up with old snapshots.
pub const MAXIMUM_VERSIONS_TO_KEEP: u8 = 50;

/// The plan would keep no version or more than [`MAXIMUM_VERSIONS_TO_KEEP`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a plan keeps between 1 and {MAXIMUM_VERSIONS_TO_KEEP} versions, not {0}")]
pub struct VersionsToKeepOutOfRange(pub u8);

/// Keeps the newest N snapshots and prunes the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionPolicy {
    versions_to_keep: NonZeroU8,
}

impl RetentionPolicy {
    /// Creates a policy keeping `versions_to_keep` snapshots, between 1 and [`MAXIMUM_VERSIONS_TO_KEEP`].
    pub fn new(versions_to_keep: u8) -> Result<Self, VersionsToKeepOutOfRange> {
        NonZeroU8::new(versions_to_keep)
            .filter(|versions| versions.get() <= MAXIMUM_VERSIONS_TO_KEEP)
            .map(|versions_to_keep| Self { versions_to_keep })
            .ok_or(VersionsToKeepOutOfRange(versions_to_keep))
    }

    /// Number of snapshots kept.
    pub fn versions_to_keep(&self) -> NonZeroU8 {
        self.versions_to_keep
    }

    /// Snapshots to delete, oldest first. The newest snapshot is never among them.
    pub fn snapshots_to_prune(&self, existing_snapshots: &[SnapshotId]) -> Vec<SnapshotId> {
        let mut oldest_first = existing_snapshots.to_vec();
        oldest_first.sort();
        let prune_count = oldest_first
            .len()
            .saturating_sub(usize::from(self.versions_to_keep.get()));
        oldest_first.truncate(prune_count);
        oldest_first
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_case::test_case;

    fn keep(versions: u8) -> RetentionPolicy {
        RetentionPolicy::new(versions).unwrap()
    }

    fn snapshot(day: u8) -> SnapshotId {
        SnapshotId::new(format!("2026-03-{day:02}T10:00:00Z").parse().unwrap())
    }

    fn snapshots(days: &[u8]) -> Vec<SnapshotId> {
        days.iter().copied().map(snapshot).collect()
    }

    #[test_case(0 ; "none")]
    #[test_case(MAXIMUM_VERSIONS_TO_KEEP + 1 ; "more than the maximum")]
    fn should_refuse_to_keep_a_number_of_versions_out_of_range(versions_to_keep: u8) {
        assert_eq!(
            RetentionPolicy::new(versions_to_keep),
            Err(VersionsToKeepOutOfRange(versions_to_keep))
        );
    }

    #[test_case(1 ; "one")]
    #[test_case(MAXIMUM_VERSIONS_TO_KEEP ; "the maximum")]
    fn should_keep_a_number_of_versions_in_range(versions_to_keep: u8) {
        assert_eq!(
            keep(versions_to_keep).versions_to_keep().get(),
            versions_to_keep
        );
    }

    #[test_case(3, &[1, 2], &[] ; "nothing when there are fewer snapshots than versions to keep")]
    #[test_case(2, &[1, 2], &[] ; "nothing when snapshot count equals versions to keep")]
    #[test_case(1, &[], &[] ; "nothing when there are no snapshots")]
    #[test_case(2, &[1, 2, 3, 4], &[1, 2] ; "oldest snapshots beyond versions to keep")]
    #[test_case(2, &[3, 1, 4, 2], &[1, 2] ; "by creation time regardless of input order")]
    fn should_prune_oldest_snapshots_beyond_versions_to_keep(
        versions_to_keep: u8,
        existing_days: &[u8],
        expected_pruned_days: &[u8],
    ) {
        let pruned = keep(versions_to_keep).snapshots_to_prune(&snapshots(existing_days));

        assert_eq!(pruned, snapshots(expected_pruned_days));
    }

    #[test]
    fn should_never_prune_the_newest_snapshot() {
        let existing = [snapshot(5), snapshot(1), snapshot(9)];

        let pruned = keep(1).snapshots_to_prune(&existing);

        assert!(!pruned.contains(&snapshot(9)));
        assert_eq!(pruned.len(), 2);
    }
}
