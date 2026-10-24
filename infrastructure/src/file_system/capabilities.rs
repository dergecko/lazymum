//! What a destination can store, found by trying, and how much space it has left.

use std::path::Path;

use application::ports::file_system::{FileSystemError, FileSystemErrorKind};
use domain::snapshot::change_plan::DestinationCapabilities;
use sysinfo::{Disk, Disks};
use uuid::Uuid;

use super::create_symbolic_link;
use super::errors::IoErrorAt;

/// Largest file FAT32 can store.
const FAT32_MAXIMUM_FILE_SIZE_IN_BYTES: u64 = 4 * 1024 * 1024 * 1024 - 1;

/// Tries hard and symbolic links in a probe folder, since only trying tells for network shares and Windows.
pub(super) fn destination_capabilities(
    path: &Path,
) -> Result<DestinationCapabilities, FileSystemError> {
    let probe = path.join(format!(".lazymum-probe-{}", Uuid::new_v4()));
    std::fs::create_dir(&probe).map_err(|error| error.at(path))?;
    let result = probe_links(&probe);
    // A probe folder that can't be removed only costs a few bytes.
    let _ = std::fs::remove_dir_all(&probe);
    let (supports_hard_links, supports_symbolic_links) = result?;
    Ok(DestinationCapabilities {
        supports_hard_links,
        supports_symbolic_links,
        maximum_file_size_in_bytes: maximum_file_size_in_bytes(path),
    })
}

fn probe_links(probe: &Path) -> Result<(bool, bool), FileSystemError> {
    let file = probe.join("file");
    std::fs::write(&file, b"probe").map_err(|error| error.at(&file))?;
    let supports_hard_links = std::fs::hard_link(&file, probe.join("hard-link")).is_ok();
    let supports_symbolic_links =
        create_symbolic_link("file", &probe.join("symbolic-link")).is_ok();
    Ok((supports_hard_links, supports_symbolic_links))
}

fn maximum_file_size_in_bytes(path: &Path) -> Option<u64> {
    let disks = Disks::new_with_refreshed_list();
    let file_system = disk_holding(&disks, path)?
        .file_system()
        .to_string_lossy()
        .to_lowercase();
    matches!(file_system.as_str(), "vfat" | "fat" | "fat32" | "msdos")
        .then_some(FAT32_MAXIMUM_FILE_SIZE_IN_BYTES)
}

pub(super) fn free_space_in_bytes(path: &Path) -> Result<u64, FileSystemError> {
    let disks = Disks::new_with_refreshed_list();
    disk_holding(&disks, path)
        .map(Disk::available_space)
        .ok_or_else(|| FileSystemError {
            path: path.to_path_buf(),
            kind: FileSystemErrorKind::Other("no drive holds this path".to_string()),
        })
}

/// The drive mounted closest to the path.
fn disk_holding<'disks>(disks: &'disks Disks, path: &Path) -> Option<&'disks Disk> {
    // Windows' `canonicalize` returns `\\?\C:\…`, but drives are mounted at `C:\…`.
    let path = dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    disks
        .list()
        .iter()
        .filter(|disk| path.starts_with(disk.mount_point()))
        .max_by_key(|disk| disk.mount_point().components().count())
}
