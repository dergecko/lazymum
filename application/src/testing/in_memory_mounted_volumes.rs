//! Volumes a test mounts and unmounts.

use std::future::{Future, ready};
use std::sync::Mutex;

use domain::absolute_path::AbsolutePath;

use crate::ports::mounted_volumes::{MountedVolume, MountedVolumes};

/// [`MountedVolumes`] showing what the test mounted.
#[derive(Debug, Default)]
pub struct InMemoryMountedVolumes {
    volumes: Mutex<Vec<MountedVolume>>,
}

impl InMemoryMountedVolumes {
    /// Mounts a volume, replacing one mounted at the same path.
    pub fn mount(&self, volume: MountedVolume) {
        let mut volumes = self.volumes.lock().unwrap();
        volumes.retain(|mounted| mounted.mount_path != volume.mount_path);
        volumes.push(volume);
    }

    /// Unmounts the volume at `mount_path`, if one is mounted there.
    pub fn unmount(&self, mount_path: &AbsolutePath) {
        self.volumes
            .lock()
            .unwrap()
            .retain(|mounted| &mounted.mount_path != mount_path);
    }
}

impl MountedVolumes for InMemoryMountedVolumes {
    fn list(&self) -> impl Future<Output = Vec<MountedVolume>> + Send {
        ready(self.volumes.lock().unwrap().clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::paths::absolute_path;

    fn stick(mount_path: &str) -> MountedVolume {
        MountedVolume {
            mount_path: absolute_path(mount_path),
            label: "STICK".to_string(),
            could_be_external: true,
        }
    }

    #[tokio::test]
    async fn should_list_what_is_mounted_until_it_is_unmounted() {
        let volumes = InMemoryMountedVolumes::default();
        volumes.mount(stick("/media/stick"));
        volumes.mount(stick("/media/other"));

        volumes.unmount(&absolute_path("/media/stick"));

        assert_eq!(volumes.list().await, vec![stick("/media/other")]);
    }
}
