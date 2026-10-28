//! Finding the plans another computer backs up to a place, so this computer can set them up too.

use std::sync::Arc;

use domain::absolute_path::AbsolutePath;
use domain::configuration::retention_policy::RetentionPolicy;
use domain::ids::BackupPlanId;
use domain::name::Name;
use domain::relative_path::RelativePath;
use domain::snapshot::plan_folder::{backups_folder, marker_file};
use domain::snapshot::plan_marker::PlanMarker;
use domain::snapshot::snapshot_folder::finished_snapshot_folders;
use domain::snapshot::snapshot_id::SnapshotId;
use domain::snapshot::snapshot_info::{SnapshotInfo, snapshot_info_file};

use crate::ports::Ports;
use crate::ports::file_system::FileSystem;
use crate::ports::repository::{Repository, RepositoryError};

/// A plan found in the backups folder of a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanOnPlace {
    /// The id from the plan folder's marker.
    pub plan_id: BackupPlanId,
    /// The plan's name from the marker, if it has a readable one.
    pub plan_name: Option<Name>,
    /// How many versions the plan keeps, from the marker.
    pub retention_policy: Option<RetentionPolicy>,
    /// The plan folder below `lazymum`.
    pub plan_folder: AbsolutePath,
    /// The plan's newest finished snapshot, `None` before the first one is finished.
    pub newest_snapshot: Option<SnapshotOnPlace>,
    /// Whether this computer already has the plan.
    pub is_set_up_here: bool,
}

/// A finished snapshot on a place, with what its info file tells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotOnPlace {
    /// When the snapshot was taken, which also orders snapshots.
    pub id: SnapshotId,
    /// The snapshot folder.
    pub folder: AbsolutePath,
    /// Which computer made it and its sources, `None` without a readable info file.
    pub info: Option<SnapshotInfo>,
}

/// Looks through a place for plans.
pub struct PlansOnPlace<P: Ports> {
    ports: Arc<P>,
}

impl<P: Ports> PlansOnPlace<P> {
    /// Creates the use case on top of the given ports.
    pub fn new(ports: Arc<P>) -> Self {
        Self { ports }
    }

    /// The plans whose folders are below `root/lazymum`, sorted by folder. A folder without them holds none.
    pub async fn find(&self, root: &AbsolutePath) -> Result<Vec<PlanOnPlace>, RepositoryError> {
        let backups_folder = backups_folder(root);
        let mut plans = Vec::new();
        for name in self.names_in(&backups_folder).await {
            let Ok(name) = RelativePath::new(&name) else {
                continue;
            };
            let plan_folder = backups_folder.join(&name);
            let Some(marker) = self.marker_in(&plan_folder).await else {
                continue;
            };
            plans.push(PlanOnPlace {
                plan_id: marker.plan_id,
                plan_name: marker.plan_name,
                retention_policy: marker.retention_policy,
                newest_snapshot: self.newest_snapshot_in(&plan_folder).await,
                plan_folder,
                is_set_up_here: self.ports.plans().find(marker.plan_id).await?.is_some(),
            });
        }
        Ok(plans)
    }

    async fn marker_in(&self, plan_folder: &AbsolutePath) -> Option<PlanMarker> {
        let contents = self
            .ports
            .file_system()
            .read_text_file(&marker_file(plan_folder))
            .await
            .ok()?;
        PlanMarker::parse(&contents).ok()
    }

    async fn newest_snapshot_in(&self, plan_folder: &AbsolutePath) -> Option<SnapshotOnPlace> {
        let newest = finished_snapshot_folders(self.names_in(plan_folder).await).pop()?;
        let folder = plan_folder.join(&newest.finished_name());
        let info = self
            .ports
            .file_system()
            .read_text_file(&folder.join(&snapshot_info_file()))
            .await
            .ok()
            .and_then(|contents| SnapshotInfo::parse(&contents).ok());
        Some(SnapshotOnPlace {
            id: newest.id(),
            folder,
            info,
        })
    }

    async fn names_in(&self, folder: &AbsolutePath) -> Vec<String> {
        self.ports
            .file_system()
            .list_directory_names(folder)
            .await
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use domain::computer::Computer;
    use domain::configuration::source_group::SourceName;
    use domain::ids::ComputerId;
    use uuid::Uuid;

    use super::*;
    use crate::testing::in_memory_ports::InMemoryPorts;
    use crate::testing::paths::{absolute_path, at_second};
    use crate::testing::stored_plan::StoredPlan;

    fn fixture() -> (Arc<InMemoryPorts>, PlansOnPlace<InMemoryPorts>) {
        let ports = Arc::new(InMemoryPorts::starting_at(
            "2026-05-12T10:00[Europe/Berlin]".parse().unwrap(),
        ));
        (ports.clone(), PlansOnPlace::new(ports))
    }

    fn plan_id(id: u128) -> BackupPlanId {
        BackupPlanId::from_uuid(Uuid::from_u128(id))
    }

    fn desktop() -> Computer {
        Computer {
            id: ComputerId::from_uuid(Uuid::from_u128(7)),
            name: Name::new("desktop").unwrap(),
        }
    }

    fn add(ports: &InMemoryPorts, path: &str, contents: &str) {
        ports
            .file_system
            .add_file(&absolute_path(path), contents.as_bytes(), at_second(0));
    }

    fn marker(id: u128, name: &str) -> String {
        PlanMarker {
            plan_id: plan_id(id),
            plan_name: Some(Name::new(name).unwrap()),
            retention_policy: None,
        }
        .to_file_contents()
    }

    #[tokio::test]
    async fn should_find_each_plan_with_its_newest_snapshot_and_the_computer_that_made_it() {
        let (ports, plans_on_place) = fixture();
        add(
            &ports,
            "/mnt/nas/lazymum/Photos/.lazymum-plan",
            &marker(1, "Photos"),
        );
        add(
            &ports,
            "/mnt/nas/lazymum/Photos/2026-05-10T10-00-00+0200/photos/a.jpg",
            "a",
        );
        let info = SnapshotInfo {
            computer: desktop(),
            source_names: vec![SourceName::new("photos").unwrap()],
        };
        add(
            &ports,
            "/mnt/nas/lazymum/Photos/2026-05-11T10-00-00+0200/.lazymum-snapshot",
            &info.to_file_contents(),
        );

        let plans = plans_on_place
            .find(&absolute_path("/mnt/nas"))
            .await
            .unwrap();

        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].plan_id, plan_id(1));
        assert_eq!(plans[0].plan_name, Some(Name::new("Photos").unwrap()));
        assert!(!plans[0].is_set_up_here);
        let newest = plans[0].newest_snapshot.as_ref().unwrap();
        assert_eq!(
            newest.folder,
            absolute_path("/mnt/nas/lazymum/Photos/2026-05-11T10-00-00+0200")
        );
        assert_eq!(newest.info, Some(info));
    }

    #[tokio::test]
    async fn should_skip_folders_without_a_plan_marker() {
        let (ports, plans_on_place) = fixture();
        add(&ports, "/mnt/nas/lazymum/Notes/readme.txt", "not a plan");
        add(&ports, "/mnt/nas/lazymum/Broken/.lazymum-plan", "garbage");

        let plans = plans_on_place
            .find(&absolute_path("/mnt/nas"))
            .await
            .unwrap();

        assert_eq!(plans, Vec::new());
    }

    #[tokio::test]
    async fn should_find_nothing_in_a_folder_without_backups() {
        let (_, plans_on_place) = fixture();

        let plans = plans_on_place
            .find(&absolute_path("/mnt/empty"))
            .await
            .unwrap();

        assert_eq!(plans, Vec::new());
    }

    #[tokio::test]
    async fn should_tell_a_plan_this_computer_already_has() {
        let (ports, plans_on_place) = fixture();
        let stored = StoredPlan::default()
            .backing_up(&["/home/anna"])
            .to(&["/mnt/nas"])
            .store(&ports)
            .await;
        add(
            &ports,
            "/mnt/nas/lazymum/Daily/.lazymum-plan",
            &marker(stored.id().as_uuid().as_u128(), "Daily"),
        );

        let plans = plans_on_place
            .find(&absolute_path("/mnt/nas"))
            .await
            .unwrap();

        assert!(plans[0].is_set_up_here);
        assert_eq!(plans[0].newest_snapshot, None);
    }
}
