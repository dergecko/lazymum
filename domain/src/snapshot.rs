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

/// A file or folder name lazymum built itself, so it is a single, valid component.
pub(crate) fn single_folder(name: &str) -> RelativePath {
    RelativePath::new(name).expect("names lazymum builds are single, valid components")
}
