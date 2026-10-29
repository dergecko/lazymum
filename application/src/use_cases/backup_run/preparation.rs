//! Deciding what a run writes and making room for it before anything is copied.

use std::collections::HashMap;

use domain::absolute_path::AbsolutePath;
use domain::configuration::sources::Sources;
use domain::relative_path::RelativePath;
use domain::run::execution_record::{FailedFile, FailureReason, RunOutcome, RunStatistics};
use domain::snapshot::change_plan::{ChangePlan, FileAction, PlannedFile, plan_changes};
use domain::snapshot::content_hash::ContentHash;
use domain::snapshot::file_metadata::{FileMetadata, Manifest};
use domain::snapshot::resumption::{ResumptionPlan, plan_resumption};
use domain::snapshot::snapshot_folder::SnapshotFolder;
use domain::snapshot::snapshot_info::SnapshotInfo;
use domain::snapshot::space_requirement::SpaceRequirement;

use super::destination::DestinationLayout;
use super::{BackupRun, Target};
use crate::ports::Ports;
use crate::ports::backup_metadata::BackupMetadata;
use crate::ports::clock::Clock;
use crate::ports::file_system::{FileSystem, FileSystemErrorKind};

/// A snapshot ready to be written: everything decided, the unfinished folder in place.
pub(super) struct PreparedSnapshot {
    pub(super) change_plan: ChangePlan,
    pub(super) resumption: ResumptionPlan,
    pub(super) snapshot: SnapshotFolder,
    pub(super) unfinished_folder: AbsolutePath,
    pub(super) previous_snapshot_folder: Option<AbsolutePath>,
    /// The previous snapshot's files, with the hashes hard linked files keep.
    pub(super) previous_manifest: Manifest,
    /// Whether the unfinished snapshot's manifest was started, so entries can be added.
    pub(super) is_manifest_started: bool,
    pub(super) source_paths: HashMap<RelativePath, AbsolutePath>,
    /// Files already known to fail, e.g. unreadable sources.
    pub(super) failed_files: Vec<FailedFile>,
    pub(super) space_requirement: SpaceRequirement,
}

impl<P: Ports> BackupRun<P> {
    /// Plans the snapshot and checks the space. Ends the run early when it can't or shouldn't start writing.
    pub(super) async fn prepare_snapshot(
        &self,
        target: &Target<'_>,
        sources_to_back_up: &Sources,
        layout: &DestinationLayout,
    ) -> Result<PreparedSnapshot, (RunOutcome, RunStatistics)> {
        let previous_snapshot_folder = layout
            .finished_snapshots
            .last()
            .map(|folder| layout.plan_folder.join(&folder.finished_name()));
        let previous_manifest = match &previous_snapshot_folder {
            Some(folder) => self.recorded_manifest_of(folder).await,
            None => Manifest::default(),
        };
        let sources = self.collect_source_files(sources_to_back_up).await;
        let change_plan = plan_changes(sources.files, &previous_manifest, &layout.capabilities);
        let ended_early = |outcome| {
            (
                outcome,
                RunStatistics {
                    change_counts: change_plan.change_counts(),
                    bytes_copied: 0,
                },
            )
        };
        // Unreadable sources are no change, but they must still be reported, so a snapshot is written.
        if layout.resumable_snapshot.is_none()
            && sources.failed_files.is_empty()
            && change_plan.changes_nothing()
            && let Some(previous_snapshot_folder) = &previous_snapshot_folder
            && self
                .holds_sources(previous_snapshot_folder, sources_to_back_up)
                .await
        {
            return Err(ended_early(RunOutcome::NothingChanged));
        }

        let snapshot = match &layout.resumable_snapshot {
            Some(resumable) => resumable.clone(),
            None => SnapshotFolder::created_after(
                &self.ports.clock().now(),
                layout.finished_snapshots.last(),
            ),
        };
        let unfinished_folder = layout
            .plan_folder
            .join(&snapshot.unfinished_name(target.computer.id));
        let already_written = if layout.resumable_snapshot.is_some() {
            self.unfinished_manifest_of(&unfinished_folder).await
        } else {
            Manifest::default()
        };
        let resumption = plan_resumption(&change_plan, &already_written);

        let space_requirement = SpaceRequirement::for_planned_files(&resumption.remaining_actions);
        let free_space = match self
            .ports
            .file_system()
            .free_space_in_bytes(&layout.root)
            .await
        {
            Ok(free_space) => free_space,
            Err(error) => return Err(ended_early(RunOutcome::Failed(error.into()))),
        };
        if let Err(insufficient) = space_requirement.check(free_space) {
            return Err(ended_early(RunOutcome::Failed(
                FailureReason::InsufficientSpace(insufficient),
            )));
        }
        if target.stop.is_cancelled() {
            return Err(ended_early(RunOutcome::Stopped));
        }
        if let Err(error) = self
            .ports
            .file_system()
            .create_directory_all(&unfinished_folder)
            .await
        {
            return Err(ended_early(RunOutcome::Failed(error.into())));
        }

        let mut failed_files = sources.failed_files;
        failed_files.extend(
            self.remove_outdated_entries(&unfinished_folder, &resumption.entries_to_remove)
                .await,
        );
        let info = SnapshotInfo {
            computer: target.computer.clone(),
            source_names: sources_to_back_up
                .list()
                .iter()
                .map(|source| source.name.clone())
                .collect(),
        };
        if let Err(error) = self
            .ports
            .backup_metadata()
            .write_snapshot_info(&unfinished_folder, &info)
            .await
        {
            return Err(ended_early(RunOutcome::Failed(error.into())));
        }
        let mut already_done = Manifest::default();
        already_done.extend(resumption.already_done.iter().map(|planned| {
            let (file, hash) = manifest_entry(planned, &previous_manifest);
            let path = &planned.file.relative_path;
            (file, already_written.content_hash(path).or(hash))
        }));
        let is_manifest_started = self
            .ports
            .backup_metadata()
            .start_manifest(&unfinished_folder, &already_done)
            .await
            .is_ok();
        Ok(PreparedSnapshot {
            change_plan,
            resumption,
            snapshot,
            unfinished_folder,
            previous_snapshot_folder,
            previous_manifest,
            is_manifest_started,
            source_paths: sources.source_paths,
            failed_files,
            space_requirement,
        })
    }

    /// Whether the snapshot holds exactly the sources of the plan, so adding an empty one still makes a snapshot.
    async fn holds_sources(&self, snapshot_folder: &AbsolutePath, sources: &Sources) -> bool {
        let names = sources.list().iter().map(|source| &source.name);
        self.info_of(snapshot_folder)
            .await
            .is_some_and(|info| info.source_names.iter().eq(names))
    }

    /// Removes entries of an unfinished snapshot that the source no longer has as they are.
    async fn remove_outdated_entries(
        &self,
        unfinished_folder: &AbsolutePath,
        entries_to_remove: &[RelativePath],
    ) -> Vec<FailedFile> {
        let mut failed_files = Vec::new();
        for entry in entries_to_remove {
            if let Err(error) = self
                .ports
                .file_system()
                .remove_file(&unfinished_folder.join(entry))
                .await
                && error.kind != FileSystemErrorKind::NotFound
            {
                failed_files.push(FailedFile {
                    relative_path: entry.clone(),
                    problem: error.kind.into(),
                });
            }
        }
        failed_files
    }
}

/// A done file as the manifest lists it. A hard linked file keeps the hash the previous snapshot knew.
pub(super) fn manifest_entry(
    planned: &PlannedFile,
    previous_manifest: &Manifest,
) -> (FileMetadata, Option<ContentHash>) {
    let content_hash = match planned.action {
        FileAction::HardLinkFromPreviousSnapshot => {
            previous_manifest.content_hash(&planned.file.relative_path)
        }
        _ => None,
    };
    (planned.file.clone(), content_hash)
}
