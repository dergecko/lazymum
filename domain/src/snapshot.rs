//! Planning one snapshot: comparing files, choosing actions, resuming and checking free space.

pub mod change_plan;
pub mod content_hash;
pub mod file_metadata;
pub mod plan_folder;
pub mod plan_marker;
pub mod restore;
pub mod resumption;
pub mod snapshot_folder;
pub mod snapshot_id;
pub mod snapshot_info;
pub mod space_requirement;
pub mod sync_decision;

use crate::relative_path::RelativePath;

/// A folder name the snapshot modules built themselves, so it is a single, valid component.
fn single_folder(name: &str) -> RelativePath {
    RelativePath::new(name).expect("snapshot and plan folder names are single, valid components")
}
