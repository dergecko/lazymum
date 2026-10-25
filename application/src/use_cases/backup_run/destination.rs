//! What a destination holds for a plan, and finishing snapshots on it.

use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_plan::BackupPlan;
use domain::configuration::destination_group::Destination;
use domain::ids::BackupPlanId;
use domain::run::execution_record::FailureReason;
use domain::snapshot::change_plan::DestinationCapabilities;
use domain::snapshot::file_metadata::Manifest;
use domain::snapshot::snapshot_folder::{
    SnapshotFolder, classify_snapshot_folders, folders_to_prune, plan_folder,
};

use super::{BackupFolder, BackupRun, Target};
use crate::ports::Ports;
use crate::ports::file_system::FileSystem;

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
        let plan_folder = plan_folder(&root, target.plan.id());
        let capabilities = self
            .ports
            .file_system()
            .destination_capabilities(&root)
            .await
            .map_err(FailureReason::from)?;

        let names = self
            .ports
            .file_system()
            .list_directory_names(&plan_folder)
            .await
            .unwrap_or_default();
        let folders = classify_snapshot_folders(names);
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

    /// Deletes every unfinished snapshot of the plan on the destination, if it is reachable.
    pub(super) async fn discard_unfinished_snapshots_on(
        &self,
        plan_id: BackupPlanId,
        destination: &Destination,
    ) {
        let Some(root) = self.reachable_root(destination).await else {
            return;
        };
        let plan_folder = plan_folder(&root, plan_id);
        let names = self
            .ports
            .file_system()
            .list_directory_names(&plan_folder)
            .await
            .unwrap_or_default();
        let folders = classify_snapshot_folders(names);
        for folder in folders.resumable.iter().chain(&folders.stale) {
            self.discard_unfinished_snapshot(&plan_folder.join(&folder.unfinished_name()))
                .await;
        }
    }

    /// The plan's newest finished snapshot on the destination.
    pub(super) async fn backup_folder_on(
        &self,
        plan_id: BackupPlanId,
        destination: &Destination,
    ) -> BackupFolder {
        let Some(root) = self.reachable_root(destination).await else {
            return BackupFolder {
                destination: destination.clone(),
                is_reachable: false,
                latest_snapshot: None,
            };
        };
        let plan_folder = plan_folder(&root, plan_id);
        let names = self
            .ports
            .file_system()
            .list_directory_names(&plan_folder)
            .await
            .unwrap_or_default();
        let latest_snapshot = classify_snapshot_folders(names)
            .finished
            .last()
            .map(|snapshot| plan_folder.join(&snapshot.finished_name()));
        BackupFolder {
            destination: destination.clone(),
            is_reachable: true,
            latest_snapshot,
        }
    }

    /// The folder backups are written below, if the destination is available.
    async fn reachable_root(&self, destination: &Destination) -> Option<AbsolutePath> {
        let root = match destination {
            Destination::LocalFolder { path } => path.clone(),
            // Finding mounted USB drives comes with the USB triggers.
            Destination::UsbDrive { .. } => return None,
        };
        self.ports
            .file_system()
            .list_directory_names(&root)
            .await
            .ok()
            .map(|_| root)
    }
}
