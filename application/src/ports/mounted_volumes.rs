//! The drives and partitions currently mounted, to notice USB drives being plugged in and out.

use std::future::Future;

use domain::absolute_path::AbsolutePath;

/// A mounted volume, e.g. a USB stick or a hard disk partition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MountedVolume {
    /// Where its files are, e.g. `/run/media/anna/STICK` or `E:\`.
    pub mount_path: AbsolutePath,
    /// The name the operating system shows, which may be empty.
    pub label: String,
    /// Whether it can be unplugged, like a USB drive.
    pub is_removable: bool,
}

/// Lists the mounted volumes.
pub trait MountedVolumes: Send + Sync {
    /// The volumes mounted right now.
    fn list(&self) -> impl Future<Output = Vec<MountedVolume>> + Send;
}
