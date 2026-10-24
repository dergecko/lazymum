//! Where snapshots live on a destination and which unfinished one to continue.

use jiff::{SignedDuration, Zoned};

use crate::absolute_path::AbsolutePath;
use crate::configuration::retention_policy::RetentionPolicy;
use crate::ids::BackupPlanId;
use crate::relative_path::RelativePath;
use crate::snapshot::snapshot_id::SnapshotId;

/// Folder on each destination that holds the snapshots of all plans.
pub const BACKUP_FOLDER_NAME: &str = "lazymum";
/// Suffix of a snapshot folder that is still being written.
pub const UNFINISHED_SUFFIX: &str = ".partial";

/// The folder holding a plan's snapshots: `<destination>/lazymum/<plan id>`.
pub fn plan_folder(destination_root: &AbsolutePath, plan_id: BackupPlanId) -> AbsolutePath {
    destination_root
        .join(&single_folder(BACKUP_FOLDER_NAME))
        .join(&single_folder(&plan_id.to_string()))
}

/// A snapshot folder, named as found on disk so a changed time zone can't break the lookup.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SnapshotFolder {
    id: SnapshotId,
    name: String,
}

impl SnapshotFolder {
    /// A new snapshot taken at `created_at`, named in its time zone.
    pub fn created_at(created_at: &Zoned) -> Self {
        Self::created_after(created_at, None)
    }

    /// A new snapshot named after `now`, but always after `latest_finished` so names never collide.
    pub fn created_after(now: &Zoned, latest_finished: Option<&SnapshotFolder>) -> Self {
        let taken_now = SnapshotId::new(now.timestamp());
        let created_at = match latest_finished {
            // Names have whole seconds, so a second run in the same second moves one second on.
            Some(latest) if latest.id >= taken_now => latest
                .id
                .created_at()
                .checked_add(SignedDuration::from_secs(1))
                .unwrap_or_else(|_| now.timestamp()),
            _ => now.timestamp(),
        };
        let id = SnapshotId::new(created_at);
        Self {
            id,
            name: id.folder_name(now.time_zone()),
        }
    }

    /// The snapshot's id, which orders snapshots by creation time.
    pub fn id(&self) -> SnapshotId {
        self.id
    }

    /// The folder's name once the snapshot is finished.
    pub fn finished_name(&self) -> RelativePath {
        single_folder(&self.name)
    }

    /// The folder's name while the snapshot is being written.
    pub fn unfinished_name(&self) -> RelativePath {
        single_folder(&format!("{}{UNFINISHED_SUFFIX}", self.name))
    }
}

/// The snapshot folders of a plan, sorted into what a run does with them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SnapshotFolders {
    /// Finished snapshots, oldest first.
    pub finished: Vec<SnapshotFolder>,
    /// The unfinished snapshot to continue, if it is newer than every finished one.
    pub resumable: Option<SnapshotFolder>,
    /// Unfinished snapshots to delete.
    pub stale: Vec<SnapshotFolder>,
}

/// Sorts the folder names found in a plan folder. Names that aren't snapshots are ignored.
pub fn classify_snapshot_folders(
    folder_names: impl IntoIterator<Item = String>,
) -> SnapshotFolders {
    let mut finished = Vec::new();
    let mut unfinished = Vec::new();
    for name in folder_names {
        if let Ok(id) = SnapshotId::from_folder_name(&name) {
            finished.push(SnapshotFolder { id, name });
        } else if let Some(snapshot_name) = name.strip_suffix(UNFINISHED_SUFFIX)
            && let Ok(id) = SnapshotId::from_folder_name(snapshot_name)
        {
            unfinished.push(SnapshotFolder {
                id,
                name: snapshot_name.to_string(),
            });
        }
    }
    finished.sort();
    unfinished.sort();

    // Only an unfinished snapshot newer than every finished one is worth continuing.
    let latest_finished = finished.last().map(SnapshotFolder::id);
    let (resumable, stale) = match unfinished.pop() {
        Some(newest) if latest_finished.is_none_or(|latest| newest.id > latest) => {
            (Some(newest), unfinished)
        }
        Some(outdated) => {
            unfinished.push(outdated);
            (None, unfinished)
        }
        None => (None, unfinished),
    };
    SnapshotFolders {
        finished,
        resumable,
        stale,
    }
}

/// The folders the retention policy removes, oldest first. The newest is never among them.
pub fn folders_to_prune(
    retention_policy: &RetentionPolicy,
    folders: &[SnapshotFolder],
) -> Vec<SnapshotFolder> {
    let ids: Vec<SnapshotId> = folders.iter().map(SnapshotFolder::id).collect();
    let ids_to_prune = retention_policy.snapshots_to_prune(&ids);
    let mut pruned: Vec<SnapshotFolder> = folders
        .iter()
        .filter(|folder| ids_to_prune.contains(&folder.id))
        .cloned()
        .collect();
    pruned.sort();
    pruned
}

/// A name known to be a single folder, e.g. a snapshot or plan folder name.
fn single_folder(name: &str) -> RelativePath {
    RelativePath::new(name)
        .expect("snapshot and plan folder names are single, non-empty components")
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU8;

    use uuid::Uuid;

    use super::*;
    use crate::test_support::{absolute_path, relative_path};

    fn names(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|text| text.to_string()).collect()
    }

    fn folder(name: &str) -> SnapshotFolder {
        classify_snapshot_folders(names(&[name])).finished.remove(0)
    }

    fn finished_names(folders: &[SnapshotFolder]) -> Vec<String> {
        folders
            .iter()
            .map(|folder| folder.finished_name().as_str().to_string())
            .collect()
    }

    #[test]
    fn should_place_plan_folder_below_the_backup_folder() {
        let plan_id = BackupPlanId::from_uuid(Uuid::from_u128(7));

        assert_eq!(
            plan_folder(&absolute_path("/mnt/nas"), plan_id),
            absolute_path(&format!("/mnt/nas/lazymum/{plan_id}"))
        );
    }

    #[test]
    fn should_name_new_snapshot_in_its_time_zone() {
        let folder =
            SnapshotFolder::created_at(&"2026-05-12T10:00:05[Europe/Berlin]".parse().unwrap());

        assert_eq!(
            folder.finished_name(),
            relative_path("2026-05-12T10-00-05+0200")
        );
        assert_eq!(
            folder.unfinished_name(),
            relative_path("2026-05-12T10-00-05+0200.partial")
        );
    }

    #[test]
    fn should_name_new_snapshot_by_its_time_when_later_than_the_latest() {
        let latest = folder("2026-05-12T09-00-00+0200");

        let new = SnapshotFolder::created_after(
            &"2026-05-12T10:00:00[Europe/Berlin]".parse().unwrap(),
            Some(&latest),
        );

        assert_eq!(
            new.finished_name(),
            relative_path("2026-05-12T10-00-00+0200")
        );
    }

    #[test]
    fn should_name_new_snapshot_one_second_after_the_latest_taken_in_the_same_second() {
        let latest = folder("2026-05-12T10-00-00+0200");

        let new = SnapshotFolder::created_after(
            &"2026-05-12T10:00:00.700[Europe/Berlin]".parse().unwrap(),
            Some(&latest),
        );

        assert_eq!(
            new.finished_name(),
            relative_path("2026-05-12T10-00-01+0200")
        );
        assert!(new.id() > latest.id());
    }

    #[test]
    fn should_name_new_snapshot_after_the_latest_when_the_clock_went_back() {
        let latest = folder("2026-05-12T10-00-00+0200");

        let new = SnapshotFolder::created_after(
            &"2026-05-12T08:00:00[Europe/Berlin]".parse().unwrap(),
            Some(&latest),
        );

        assert_eq!(
            new.finished_name(),
            relative_path("2026-05-12T10-00-01+0200")
        );
    }

    #[test]
    fn should_sort_finished_snapshots_oldest_first() {
        let folders = classify_snapshot_folders(names(&[
            "2026-05-12T10-00-00+0200",
            "2026-05-10T10-00-00+0200",
        ]));

        assert_eq!(
            finished_names(&folders.finished),
            names(&["2026-05-10T10-00-00+0200", "2026-05-12T10-00-00+0200"])
        );
        assert_eq!(folders.resumable, None);
    }

    #[test]
    fn should_resume_unfinished_snapshot_newer_than_every_finished_one() {
        let folders = classify_snapshot_folders(names(&[
            "2026-05-10T10-00-00+0200",
            "2026-05-12T09-00-00+0200.partial",
        ]));

        assert_eq!(folders.resumable, Some(folder("2026-05-12T09-00-00+0200")));
        assert_eq!(folders.stale, Vec::new());
    }

    #[test]
    fn should_treat_unfinished_snapshot_older_than_a_finished_one_as_stale() {
        let folders = classify_snapshot_folders(names(&[
            "2026-05-12T09-00-00+0200",
            "2026-05-12T08-00-00+0200.partial",
        ]));

        assert_eq!(folders.resumable, None);
        assert_eq!(
            finished_names(&folders.stale),
            names(&["2026-05-12T08-00-00+0200"])
        );
    }

    #[test]
    fn should_resume_only_the_newest_of_several_unfinished_snapshots() {
        let folders = classify_snapshot_folders(names(&[
            "2026-05-12T09-00-00+0200.partial",
            "2026-05-12T08-00-00+0200.partial",
        ]));

        assert_eq!(folders.resumable, Some(folder("2026-05-12T09-00-00+0200")));
        assert_eq!(
            finished_names(&folders.stale),
            names(&["2026-05-12T08-00-00+0200"])
        );
    }

    #[test]
    fn should_ignore_folders_that_are_not_snapshots() {
        let folders =
            classify_snapshot_folders(names(&["notes.txt", "photos.partial", ".lazymum-id"]));

        assert_eq!(folders, SnapshotFolders::default());
    }

    #[test]
    fn should_keep_folder_names_as_found_on_disk() {
        let folders = classify_snapshot_folders(names(&["2026-05-12T03-00-00-0500"]));

        assert_eq!(
            finished_names(&folders.finished),
            names(&["2026-05-12T03-00-00-0500"])
        );
    }

    #[test]
    fn should_prune_the_oldest_folders_beyond_the_versions_to_keep() {
        let folders = classify_snapshot_folders(names(&[
            "2026-05-10T10-00-00+0200",
            "2026-05-11T10-00-00+0200",
            "2026-05-12T10-00-00+0200",
        ]))
        .finished;
        let retention_policy = RetentionPolicy::new(NonZeroU8::new(2).unwrap());

        let pruned = folders_to_prune(&retention_policy, &folders);

        assert_eq!(
            finished_names(&pruned),
            names(&["2026-05-10T10-00-00+0200"])
        );
    }
}
