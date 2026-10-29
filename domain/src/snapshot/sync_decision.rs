//! Deciding whether another computer's backup waits to be synced, and which snapshot both computers started from.

use crate::ids::ComputerId;
use crate::snapshot::snapshot_id::SnapshotId;

/// A finished snapshot and the computer that made it, `None` when its info file can't be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnownSnapshot {
    /// The snapshot.
    pub id: SnapshotId,
    /// The computer that made it.
    pub computer: Option<ComputerId>,
}

/// Whether `newest`, the newest snapshot on a destination, is another computer's backup not synced yet.
///
/// A snapshot of this computer is newer than anything older another computer made, so nothing waits then.
pub fn is_waiting(
    newest: &KnownSnapshot,
    this_computer: ComputerId,
    last_synced: Option<SnapshotId>,
) -> bool {
    newest
        .computer
        .is_some_and(|computer| computer != this_computer)
        && last_synced.is_none_or(|synced| newest.id > synced)
}

/// The newest snapshot this computer made or last synced, the state both computers started from.
pub fn sync_base(
    snapshots: &[KnownSnapshot],
    this_computer: ComputerId,
    last_synced: Option<SnapshotId>,
) -> Option<SnapshotId> {
    snapshots
        .iter()
        .filter(|snapshot| {
            snapshot.computer == Some(this_computer) || Some(snapshot.id) == last_synced
        })
        .map(|snapshot| snapshot.id)
        .max()
}

#[cfg(test)]
mod tests {
    use test_case::test_case;
    use uuid::Uuid;

    use super::*;
    use crate::test_support::at_second;

    const THIS: u128 = 1;
    const OTHER: u128 = 2;

    fn computer(number: u128) -> ComputerId {
        ComputerId::from_uuid(Uuid::from_u128(number))
    }

    fn snapshot(second: i64) -> SnapshotId {
        SnapshotId::new(at_second(second))
    }

    fn made_by(second: i64, computer_number: Option<u128>) -> KnownSnapshot {
        KnownSnapshot {
            id: snapshot(second),
            computer: computer_number.map(computer),
        }
    }

    #[test_case(made_by(20, Some(OTHER)), None, true ; "another computer's backup never synced")]
    #[test_case(made_by(20, Some(OTHER)), Some(10), true ; "another computer's backup newer than the last sync")]
    #[test_case(made_by(20, Some(OTHER)), Some(20), false ; "the backup synced last")]
    #[test_case(made_by(20, Some(THIS)), None, false ; "this computer's own backup")]
    #[test_case(made_by(20, None), None, false ; "a backup without readable info")]
    fn should_tell_whether_a_sync_waits(
        newest: KnownSnapshot,
        last_synced_second: Option<i64>,
        expected: bool,
    ) {
        let last_synced = last_synced_second.map(snapshot);

        assert_eq!(is_waiting(&newest, computer(THIS), last_synced), expected);
    }

    #[test_case(&[made_by(10, Some(THIS)), made_by(20, Some(OTHER))], None, Some(10) ; "this computer's newest backup")]
    #[test_case(&[made_by(10, Some(THIS)), made_by(20, Some(OTHER)), made_by(30, Some(OTHER))], Some(20), Some(20) ; "the last sync after this computer's backup")]
    #[test_case(&[made_by(10, Some(OTHER)), made_by(20, Some(THIS))], Some(10), Some(20) ; "this computer's backup after the last sync")]
    #[test_case(&[made_by(10, None), made_by(20, Some(OTHER))], Some(10), Some(10) ; "the last sync without readable info")]
    #[test_case(&[made_by(10, Some(OTHER)), made_by(20, None)], None, None ; "nothing of this computer")]
    fn should_find_the_snapshot_both_computers_started_from(
        snapshots: &[KnownSnapshot],
        last_synced_second: Option<i64>,
        expected_second: Option<i64>,
    ) {
        let last_synced = last_synced_second.map(snapshot);

        assert_eq!(
            sync_base(snapshots, computer(THIS), last_synced),
            expected_second.map(snapshot)
        );
    }
}
