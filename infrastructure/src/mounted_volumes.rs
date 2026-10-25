//! The volumes the operating system has mounted, read with `sysinfo`.

use std::path::Path;

use application::ports::mounted_volumes::{MountedVolume, MountedVolumes};
use domain::absolute_path::AbsolutePath;
use sysinfo::{Disk, Disks};

/// [`MountedVolumes`] of this computer.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemMountedVolumes;

impl MountedVolumes for SystemMountedVolumes {
    async fn list(&self) -> Vec<MountedVolume> {
        // Reading the disks asks the operating system, so it runs off the async threads.
        tokio::task::spawn_blocking(|| {
            Disks::new_with_refreshed_list()
                .list()
                .iter()
                .filter_map(mounted_volume)
                .collect()
        })
        .await
        .unwrap_or_default()
    }
}

fn mounted_volume(disk: &Disk) -> Option<MountedVolume> {
    let mount_path = AbsolutePath::new(disk.mount_point()).ok()?;
    Some(MountedVolume {
        label: label(disk.name().to_string_lossy().as_ref(), disk.mount_point()),
        mount_path,
        is_removable: disk.is_removable(),
    })
}

/// Windows reports the volume's label as its name, Linux the device like `/dev/sdb1`.
fn label(name: &str, mount_point: &Path) -> String {
    if !name.is_empty() && !name.starts_with("/dev/") {
        return name.to_string();
    }
    // Linux desktops mount drives at a folder named after their label, e.g. `/run/media/anna/STICK`.
    mount_point
        .file_name()
        .map(|folder| folder.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use test_case::test_case;

    use super::*;

    #[test_case("STICK", "E:\\", "STICK" ; "the name windows reports")]
    #[test_case("/dev/sdb1", "/run/media/anna/STICK", "STICK" ; "the folder linux mounts the device at")]
    #[test_case("", "/media/BACKUP", "BACKUP" ; "no name")]
    fn should_name_a_volume_like_the_operating_system_shows_it(
        name: &str,
        mount_point: &str,
        expected: &str,
    ) {
        assert_eq!(label(name, Path::new(mount_point)), expected);
    }

    #[tokio::test]
    async fn should_list_the_volume_holding_the_working_folder() {
        let working_folder = dunce::canonicalize(std::env::current_dir().unwrap()).unwrap();

        let volumes = SystemMountedVolumes.list().await;

        assert!(
            volumes
                .iter()
                .any(|volume| working_folder.starts_with(volume.mount_path.as_path())),
            "{volumes:?}"
        );
    }
}
