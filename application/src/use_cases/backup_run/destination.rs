//! What a destination holds for a plan, and finishing snapshots on it.

use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_place::BackupPlace;
use domain::configuration::backup_plan::{BackupPlan, check_destinations_outside_sources};
use domain::configuration::destinations::Destination;
use domain::ids::{BackupPlanId, ComputerId};
use domain::relative_path::RelativePath;
use domain::run::execution_record::FailureReason;
use domain::snapshot::change_plan::DestinationCapabilities;
use domain::snapshot::file_metadata::Manifest;
use domain::snapshot::file_metadata::is_lazymum_file;
use domain::snapshot::plan_folder::{backups_folder, plan_folder_name};
use domain::snapshot::plan_marker::PlanMarker;
use domain::snapshot::snapshot_folder::{
    SnapshotFolder, SnapshotFolders, classify_snapshot_folders, finished_snapshot_folders,
    folders_to_prune,
};

use super::{BackupRun, NewestSnapshot, Target};
use crate::ports::Ports;
use crate::ports::backup_metadata::BackupMetadata;
use crate::ports::file_system::{FileSystem, FileSystemError};
use crate::ports::repository::Repository;
use crate::use_cases::backup_places::place_root;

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
pub(super) struct PlanFolderSearch {
    backups_folder: AbsolutePath,
    /// The folder whose marker names the plan.
    pub(super) own_folder: Option<AbsolutePath>,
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
        // A drive is only known to lie inside a source once it is mounted.
        check_destinations_outside_sources(target.plan.sources(), std::slice::from_ref(&root))
            .map_err(FailureReason::DestinationInsideSource)?;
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

        let computer = target.computer.id;
        let folders = self.snapshot_folders_in(&plan_folder, computer).await;
        for stale in &folders.stale {
            // A stale folder that can't be deleted now is deleted by a later run.
            let _ = self
                .ports
                .file_system()
                .remove_directory_recursively(&stale.unfinished_in(&plan_folder, computer))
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

    /// The files a snapshot holds, from its finished manifest or else by walking it.
    pub(super) async fn recorded_manifest_of(&self, snapshot_folder: &AbsolutePath) -> Manifest {
        match self
            .ports
            .backup_metadata()
            .read_manifest(snapshot_folder)
            .await
        {
            Ok(recorded) if recorded.is_complete => recorded.manifest,
            _ => self.manifest_of(snapshot_folder).await,
        }
    }

    /// What an unfinished snapshot holds, by walking it, with the hashes its manifest knows for unchanged files.
    pub(super) async fn unfinished_manifest_of(&self, snapshot_folder: &AbsolutePath) -> Manifest {
        let walked = self.manifest_of(snapshot_folder).await;
        let Ok(recorded) = self
            .ports
            .backup_metadata()
            .read_manifest(snapshot_folder)
            .await
        else {
            return walked;
        };
        let hashes: Vec<_> = walked
            .files()
            .filter(|file| {
                recorded
                    .manifest
                    .get(&file.relative_path)
                    .is_some_and(|known| file.is_unchanged_since(known))
            })
            .filter_map(|file| {
                let hash = recorded.manifest.content_hash(&file.relative_path)?;
                Some((file.relative_path.clone(), hash))
            })
            .collect();
        walked.with_content_hashes(hashes)
    }

    /// The backed up files in a snapshot folder. An unreadable folder only costs a full copy.
    pub(super) async fn manifest_of(&self, snapshot_folder: &AbsolutePath) -> Manifest {
        self.ports
            .file_system()
            .walk(snapshot_folder)
            .await
            .map(|walked| {
                Manifest::new(
                    walked
                        .files
                        .into_iter()
                        .filter(|file| !is_lazymum_file(&file.relative_path)),
                )
            })
            .unwrap_or_default()
    }

    /// Gives the unfinished snapshot its final name and applies the retention policy.
    pub(super) async fn finish_snapshot(
        &self,
        plan: &BackupPlan,
        layout: DestinationLayout,
        snapshot: SnapshotFolder,
        unfinished_folder: &AbsolutePath,
    ) -> Result<(), FailureReason> {
        self.ports
            .file_system()
            .rename(
                unfinished_folder,
                &snapshot.finished_in(&layout.plan_folder),
            )
            .await?;
        let mut snapshots = layout.finished_snapshots;
        snapshots.push(snapshot);
        for folder in folders_to_prune(&plan.retention_policy(), &snapshots) {
            // A snapshot that can't be pruned now is pruned by a later run.
            let _ = self
                .ports
                .file_system()
                .remove_directory_recursively(&folder.finished_in(&layout.plan_folder))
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

    /// Deletes every unfinished snapshot `computer` wrote for the plan on the destination.
    ///
    /// `false` if the destination isn't reachable.
    pub(super) async fn discard_unfinished_snapshots_on(
        &self,
        plan_id: BackupPlanId,
        destination: &Destination,
        computer: ComputerId,
    ) -> bool {
        let Some(root) = self.reachable_root(destination).await else {
            return false;
        };
        let Some(plan_folder) = self.find_plan_folder(&root, plan_id).await.own_folder else {
            return true;
        };
        let folders = self.snapshot_folders_in(&plan_folder, computer).await;
        for folder in folders.resumable.iter().chain(&folders.stale) {
            self.discard_unfinished_snapshot(&folder.unfinished_in(&plan_folder, computer))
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
                .finished_snapshots_in(&plan_folder)
                .await
                .last()
                .map(|snapshot| snapshot.finished_in(&plan_folder));
        }
        NewestSnapshot {
            destination: destination.clone(),
            is_reachable: true,
            snapshot_folder,
        }
    }

    /// The snapshot folders in a plan folder as `computer` sees them. A missing or unreadable folder holds none.
    async fn snapshot_folders_in(
        &self,
        plan_folder: &AbsolutePath,
        computer: ComputerId,
    ) -> SnapshotFolders {
        classify_snapshot_folders(self.names_in(plan_folder).await, computer)
    }

    /// The finished snapshots in a plan folder, oldest first.
    pub(super) async fn finished_snapshots_in(
        &self,
        plan_folder: &AbsolutePath,
    ) -> Vec<SnapshotFolder> {
        finished_snapshot_folders(self.names_in(plan_folder).await)
    }

    async fn names_in(&self, folder: &AbsolutePath) -> Vec<String> {
        self.ports
            .file_system()
            .list_directory_names(folder)
            .await
            .unwrap_or_default()
    }

    /// The plan's folder named after the plan, created with its marker or renamed if needed.
    ///
    /// The marker is rewritten, so another computer setting up the plan sees its current name.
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
        let backup_metadata = self.ports.backup_metadata();
        let marker = PlanMarker {
            plan_id: plan.id(),
            plan_name: Some(plan.name().clone()),
            retention_policy: Some(plan.retention_policy()),
        };
        match search.own_folder {
            Some(own_folder) => {
                // A folder that can't be renamed now keeps its old name until a later run.
                let folder = if own_folder == wanted_folder {
                    own_folder
                } else {
                    match file_system.rename(&own_folder, &wanted_folder).await {
                        Ok(()) => wanted_folder,
                        Err(_) => own_folder,
                    }
                };
                // The marker still names the plan, so an outdated description costs nothing.
                let _ = backup_metadata.write_plan_marker(&folder, &marker).await;
                Ok(folder)
            }
            None => {
                file_system.create_directory_all(&wanted_folder).await?;
                backup_metadata
                    .write_plan_marker(&wanted_folder, &marker)
                    .await?;
                Ok(wanted_folder)
            }
        }
    }

    /// Looks through the backups folder for the folder whose marker names the plan.
    pub(super) async fn find_plan_folder(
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

    pub(super) async fn plan_named_by_marker(&self, folder: &AbsolutePath) -> Option<BackupPlanId> {
        let marker = self.ports.backup_metadata().read_plan_marker(folder).await;
        marker.ok().map(|marker| marker.plan_id)
    }

    /// The folder backups are written below, if the destination is available.
    ///
    /// A missing folder inside the place is created when the run starts writing.
    pub(super) async fn reachable_root(&self, destination: &Destination) -> Option<AbsolutePath> {
        let place = self.place_of(destination).await?;
        let root = place_root(self.ports.as_ref(), &place).await?;
        Some(destination.folder_in(root))
    }

    /// The backup place the destination is in, `None` when it is gone or can't be read.
    pub(super) async fn place_of(&self, destination: &Destination) -> Option<BackupPlace> {
        self.ports
            .backup_places()
            .find(destination.place_id)
            .await
            .ok()
            .flatten()
    }
}
