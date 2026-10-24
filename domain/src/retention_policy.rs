//! How many backup versions a plan keeps on each destination.

use std::num::NonZeroU8;

use crate::snapshot::SnapshotId;

/// Keeps the newest N snapshots and prunes the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionPolicy {
    versions_to_keep: NonZeroU8,
}

impl RetentionPolicy {
    /// Creates a policy keeping `versions_to_keep` snapshots.
    pub fn new(versions_to_keep: NonZeroU8) -> Self {
        Self { versions_to_keep }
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

    fn keep(versions: u8) -> RetentionPolicy {
        RetentionPolicy::new(NonZeroU8::new(versions).unwrap())
    }

    fn snapshot(day: u8) -> SnapshotId {
        SnapshotId::new(format!("2026-03-{day:02}T10:00:00Z").parse().unwrap())
    }

    #[test]
    fn should_prune_nothing_when_there_are_fewer_snapshots_than_versions_to_keep() {
        let pruned = keep(3).snapshots_to_prune(&[snapshot(1), snapshot(2)]);

        assert!(pruned.is_empty());
    }

    #[test]
    fn should_prune_nothing_when_snapshot_count_equals_versions_to_keep() {
        let pruned = keep(2).snapshots_to_prune(&[snapshot(1), snapshot(2)]);

        assert!(pruned.is_empty());
    }

    #[test]
    fn should_prune_oldest_snapshots_beyond_versions_to_keep() {
        let existing = [snapshot(1), snapshot(2), snapshot(3), snapshot(4)];

        let pruned = keep(2).snapshots_to_prune(&existing);

        assert_eq!(pruned, vec![snapshot(1), snapshot(2)]);
    }

    #[test]
    fn should_prune_by_creation_time_regardless_of_input_order() {
        let existing = [snapshot(3), snapshot(1), snapshot(4), snapshot(2)];

        let pruned = keep(2).snapshots_to_prune(&existing);

        assert_eq!(pruned, vec![snapshot(1), snapshot(2)]);
    }

    #[test]
    fn should_never_prune_the_newest_snapshot() {
        let existing = [snapshot(5), snapshot(1), snapshot(9)];

        let pruned = keep(1).snapshots_to_prune(&existing);

        assert!(!pruned.contains(&snapshot(9)));
        assert_eq!(pruned.len(), 2);
    }

    #[test]
    fn should_prune_nothing_when_there_are_no_snapshots() {
        assert!(keep(1).snapshots_to_prune(&[]).is_empty());
    }
}
