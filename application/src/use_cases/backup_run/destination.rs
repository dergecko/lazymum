//! What a destination holds for a plan, and finishing snapshots on it.

use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_plan::BackupPlan;
use domain::configuration::destination_group::Destination;
use domain::ids::{BackupPlanId, DeviceId};
use domain::relative_path::RelativePath;
use domain::run::execution_record::FailureReason;
use domain::snapshot::change_plan::DestinationCapabilities;
use domain::snapshot::file_metadata::Manifest;
use domain::snapshot::plan_folder::{backups_folder, marker_file, plan_folder_name};
use domain::snapshot::snapshot_folder::{
    SnapshotFolder, SnapshotFolders, classify_snapshot_folders, folders_to_prune,
};
use domain::usb::marker_file::{Marker, marker_file_on};

use super::{BackupRun, NewestSnapshot, Target};
use crate::ports::Ports;
use crate::ports::file_system::{FileSystem, FileSystemError};
use crate::ports::mounted_volumes::MountedVolumes;

/// What a destination holds for the plan, found before the run starts writing.
pub(super) struct DestinationLayout {
    pub(super) root: AbsolutePath,
    pub(super) plan_folder: AbsolutePath,
    pub(super) capabilities: DestinationCapabilities,
    /// Finished snapshots, oldest first.
    pub(super) finished_snapshots: Vec<SnapshotFolder>,
    /// The unfinished snapshot to continue.
    pub(super) resumable_snapshot: Option<SnapshotFolder>,
}

/// What the backups folder of a destination holds, as far as one plan is concerned.
struct PlanFolderSearch {
    backups_folder: AbsolutePath,
    /// The folder whose marker names the plan.
    own_folder: Option<AbsolutePath>,
    /// Names of every other entry, which the plan's folder must not use.
    taken_names: Vec<String>,
}

impl<P: Ports> BackupRun<P> {
    /// Finds the plan's snapshots on the destination and deletes stale unfinished ones.
    pub(super) async fn inspect_destination(
        &self,
        target: &Target<'_>,
    ) -> Result<DestinationLayout, FailureReason> {
        let root = self
            .reachable_root(target.destination)
            .await
            .ok_or(FailureReason::DestinationUnreachable)?;
        // The folder on a drive may not exist yet, and probing writes into it.
        self.ports
            .file_system()
            .create_directory_all(&root)
            .await
            .map_err(FailureReason::from)?;
        let capabilities = self
            .ports
            .file_system()
            .destination_capabilities(&root)
            .await
            .map_err(FailureReason::from)?;
        let plan_folder = self.prepare_plan_folder(&root, target.plan).await?;

        let folders = self.snapshot_folders_in(&plan_folder).await;
        for stale in &folders.stale {
            // A stale folder that can't be deleted now is deleted by a later run.
            let _ = self
                .ports
                .file_system()
                .remove_directory_recursively(&plan_folder.join(&stale.unfinished_name()))
                .await;
        }
        Ok(DestinationLayout {
            root,
            plan_folder,
            capabilities,
            finished_snapshots: folders.finished,
            resumable_snapshot: folders.resumable,
        })
    }

    /// The files in a snapshot folder. An unreadable folder only costs a full copy.
    pub(super) async fn manifest_of(&self, snapshot_folder: &AbsolutePath) -> Manifest {
        self.ports
            .file_system()
            .walk(snapshot_folder)
            .await
            .map(|walked| Manifest::new(walked.files))
            .unwrap_or_default()
    }

    /// Gives the unfinished snapshot its final name and applies the retention policy.
    pub(super) async fn finish_snapshot(
        &self,
        plan: &BackupPlan,
        layout: DestinationLayout,
        snapshot: SnapshotFolder,
    ) -> Result<(), FailureReason> {
        self.ports
            .file_system()
            .rename(
                &layout.plan_folder.join(&snapshot.unfinished_name()),
                &layout.plan_folder.join(&snapshot.finished_name()),
            )
            .await?;
        let mut snapshots = layout.finished_snapshots;
        snapshots.push(snapshot);
        for folder in folders_to_prune(&plan.retention_policy(), &snapshots) {
            // A snapshot that can't be pruned now is pruned by a later run.
            let _ = self
                .ports
                .file_system()
                .remove_directory_recursively(&layout.plan_folder.join(&folder.finished_name()))
                .await;
        }
        Ok(())
    }

    /// Deletes an unfinished snapshot that can't be completed.
    pub(super) async fn discard_unfinished_snapshot(&self, unfinished_folder: &AbsolutePath) {
        // A folder that can't be deleted now is deleted as stale by a later run.
        let _ = self
            .ports
            .file_system()
            .remove_directory_recursively(unfinished_folder)
            .await;
    }

    /// Deletes every unfinished snapshot of the plan on the destination. `false` if it isn't reachable.
    pub(super) async fn discard_unfinished_snapshots_on(
        &self,
        plan_id: BackupPlanId,
        destination: &Destination,
    ) -> bool {
        let Some(root) = self.reachable_root(destination).await else {
            return false;
        };
        let Some(plan_folder) = self.find_plan_folder(&root, plan_id).await.own_folder else {
            return true;
        };
        let folders = self.snapshot_folders_in(&plan_folder).await;
        for folder in folders.resumable.iter().chain(&folders.stale) {
            self.discard_unfinished_snapshot(&plan_folder.join(&folder.unfinished_name()))
                .await;
        }
        true
    }

    /// The plan's newest finished snapshot on the destination.
    pub(super) async fn newest_snapshot_on(
        &self,
        plan_id: BackupPlanId,
        destination: &Destination,
    ) -> NewestSnapshot {
        let Some(root) = self.reachable_root(destination).await else {
            return NewestSnapshot {
                destination: destination.clone(),
                is_reachable: false,
                snapshot_folder: None,
            };
        };
        let mut snapshot_folder = None;
        if let Some(plan_folder) = self.find_plan_folder(&root, plan_id).await.own_folder {
            snapshot_folder = self
                .snapshot_folders_in(&plan_folder)
                .await
                .finished
                .last()
                .map(|snapshot| plan_folder.join(&snapshot.finished_name()));
        }
        NewestSnapshot {
            destination: destination.clone(),
            is_reachable: true,
            snapshot_folder,
        }
    }

    /// The snapshot folders in a plan folder. A missing or unreadable folder holds none.
    async fn snapshot_folders_in(&self, plan_folder: &AbsolutePath) -> SnapshotFolders {
        let names = self
            .ports
            .file_system()
            .list_directory_names(plan_folder)
            .await
            .unwrap_or_default();
        classify_snapshot_folders(names)
    }

    /// The plan's folder named after the plan, created with its marker or renamed if needed.
    async fn prepare_plan_folder(
        &self,
        root: &AbsolutePath,
        plan: &BackupPlan,
    ) -> Result<AbsolutePath, FileSystemError> {
        let search = self.find_plan_folder(root, plan.id()).await;
        let wanted_folder = search
            .backups_folder
            .join(&plan_folder_name(plan.name(), &search.taken_names));
        let file_system = self.ports.file_system();
        match search.own_folder {
            Some(own_folder) if own_folder == wanted_folder => Ok(own_folder),
            Some(own_folder) => {
                // A folder that can't be renamed now keeps its old name until a later run.
                match file_system.rename(&own_folder, &wanted_folder).await {
                    Ok(()) => Ok(wanted_folder),
                    Err(_) => Ok(own_folder),
                }
            }
            None => {
                file_system.create_directory_all(&wanted_folder).await?;
                file_system
                    .write_text_file(&marker_file(&wanted_folder), &format!("{}\n", plan.id()))
                    .await?;
                Ok(wanted_folder)
            }
        }
    }

    /// Looks through the backups folder for the folder whose marker names the plan.
    async fn find_plan_folder(
        &self,
        root: &AbsolutePath,
        plan_id: BackupPlanId,
    ) -> PlanFolderSearch {
        let backups_folder = backups_folder(root);
        let names = self
            .ports
            .file_system()
            .list_directory_names(&backups_folder)
            .await
            .unwrap_or_default();
        let mut search = PlanFolderSearch {
            backups_folder,
            own_folder: None,
            taken_names: Vec::new(),
        };
        for name in names {
            let folder = RelativePath::new(&name)
                .ok()
                .map(|name| search.backups_folder.join(&name));
            let is_own = match &folder {
                Some(folder) if search.own_folder.is_none() => {
                    self.plan_named_by_marker(folder).await == Some(plan_id)
                }
                _ => false,
            };
            if is_own {
                search.own_folder = folder;
            } else {
                search.taken_names.push(name);
            }
        }
        search
    }

    async fn plan_named_by_marker(&self, folder: &AbsolutePath) -> Option<BackupPlanId> {
        let contents = self
            .ports
            .file_system()
            .read_text_file(&marker_file(folder))
            .await
            .ok()?;
        contents.parse().ok()
    }

    /// The folder backups are written below, if the destination is available.
    pub(super) async fn reachable_root(&self, destination: &Destination) -> Option<AbsolutePath> {
        match destination {
            // A local folder must exist, so a share that isn't mounted doesn't fill the local disk.
            Destination::LocalFolder { path } => self
                .ports
                .file_system()
                .list_directory_names(path)
                .await
                .ok()
                .map(|_| path.clone()),
            // A missing folder on a plugged-in drive is created when the run starts writing.
            Destination::UsbDrive {
                device_id,
                subfolder,
            } => {
                let volume = self.mounted_drive(*device_id).await?;
                Some(match subfolder {
                    Some(subfolder) => volume.join(subfolder),
                    None => volume,
                })
            }
        }
    }

    /// Where the drive whose marker holds `device_id` is mounted, if it is plugged in.
    async fn mounted_drive(&self, device_id: DeviceId) -> Option<AbsolutePath> {
        for volume in self.ports.mounted_volumes().list().await {
            let marker = self
                .ports
                .file_system()
                .read_text_file(&marker_file_on(&volume.mount_path))
                .await;
            if let Ok(marker) = marker
                && Marker::parse(&marker).is_ok_and(|marker| marker.device_id == device_id)
            {
                return Some(volume.mount_path);
            }
        }
        None
    }
}
