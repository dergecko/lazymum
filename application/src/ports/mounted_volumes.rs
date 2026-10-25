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
    /// Whether it could be a drive plugged in from outside, like a USB stick or an external disk.
    ///
    /// Operating systems only call sticks and card readers removable, so adapters also count drives
    /// the system doesn't run from.
    pub could_be_external: bool,
}

/// Lists the mounted volumes.
pub trait MountedVolumes: Send + Sync {
    /// The volumes mounted right now.
    fn list(&self) -> impl Future<Output = Vec<MountedVolume>> + Send;
}
