//! Setting up a plan found in the backups on a folder or drive: where to look, which plan, and its folders here.

use std::path::PathBuf;

use api::ids::BackupPlaceId;
use api::messages::RejectionReason;
use api::views::{
    ConnectedDriveView, DestinationChoiceView, DestinationView, PlanAdoptionView, PlanOnPlaceView,
    PlanOptionsView, SourceView, UsbTriggerModeView,
};

/// Name of the folder holding the backups on a place, which users may pick instead of the place itself.
const BACKUP_FOLDER_NAME: &str = "lazymum";

/// Versions kept when the backup doesn't tell.
const DEFAULT_VERSIONS_TO_KEEP: u8 = 3;

/// Where the backups are looked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdoptionPlace {
    /// A folder, such as one on a NAS.
    Folder(PathBuf),
    /// A drive this computer knows, at its current mount path.
    Drive {
        /// The drive's place.
        place_id: BackupPlaceId,
        /// Where it is mounted right now.
        mount_path: PathBuf,
    },
}

impl AdoptionPlace {
    /// The folder holding the `lazymum` folder.
    pub fn folder(&self) -> &PathBuf {
        match self {
            Self::Folder(folder) => folder,
            Self::Drive { mount_path, .. } => mount_path,
        }
    }

    fn destination(&self) -> DestinationChoiceView {
        match self {
            Self::Folder(path) => DestinationChoiceView::NewFolder { path: path.clone() },
            Self::Drive { place_id, .. } => DestinationChoiceView::Place(DestinationView {
                place_id: *place_id,
                subfolder: None,
            }),
        }
    }
}

/// The plan the user picked, with what they choose for it on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChosenPlan {
    /// The plan as found on the place.
    pub found: PlanOnPlaceView,
    /// The name on this computer.
    pub name: String,
    /// Each folder of the backup with the folder chosen for it here, `None` until chosen.
    pub folders: Vec<(String, Option<PathBuf>)>,
    /// How many versions are kept.
    pub versions_to_keep: u8,
}

/// The screen setting up a plan from a backup.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Adoption {
    /// The drives plugged in right now, to look on.
    pub drives: Vec<ConnectedDriveView>,
    /// Where the backups are looked for, once chosen.
    pub place: Option<AdoptionPlace>,
    /// The plans found there, `None` while looking.
    pub found: Option<Vec<PlanOnPlaceView>>,
    /// The plan being set up.
    pub chosen: Option<ChosenPlan>,
    /// A drive is being made known to this computer, or the plan is being set up.
    pub is_waiting: bool,
    /// Why the engine refused, shown until the next try.
    pub rejection: Option<RejectionReason>,
}

impl Adoption {
    /// Looks in `folder`, or in the folder above it when the user picked the `lazymum` folder itself.
    pub fn look_in_folder(&mut self, folder: PathBuf) {
        let folder = match (folder.file_name(), folder.parent()) {
            (Some(name), Some(parent)) if name == BACKUP_FOLDER_NAME => parent.to_path_buf(),
            _ => folder,
        };
        self.look_in(AdoptionPlace::Folder(folder));
    }

    /// Looks on a drive this computer knows.
    pub fn look_on_drive(&mut self, place_id: BackupPlaceId, mount_path: PathBuf) {
        self.look_in(AdoptionPlace::Drive {
            place_id,
            mount_path,
        });
    }

    fn look_in(&mut self, place: AdoptionPlace) {
        self.place = Some(place);
        self.found = None;
        self.chosen = None;
        self.rejection = None;
    }

    /// Picks a found plan to set up, with its name and versions from the backup.
    pub fn choose(&mut self, found: PlanOnPlaceView) {
        let folders = found
            .newest_backup
            .iter()
            .flat_map(|backup| &backup.source_names)
            .map(|name| (name.clone(), None))
            .collect();
        self.chosen = Some(ChosenPlan {
            name: found.plan_name.clone().unwrap_or_default(),
            versions_to_keep: found.versions_to_keep.unwrap_or(DEFAULT_VERSIONS_TO_KEEP),
            folders,
            found,
        });
        self.rejection = None;
    }

    /// Chooses the folder on this computer for the backup's folder at `index`.
    pub fn choose_folder(&mut self, index: usize, folder: PathBuf) {
        if let Some(entry) = self
            .chosen
            .as_mut()
            .and_then(|chosen| chosen.folders.get_mut(index))
        {
            entry.1 = Some(folder);
        }
    }

    /// Whether the plan can be set up: named, every folder chosen, and nothing on its way.
    pub fn can_adopt(&self) -> bool {
        !self.is_waiting
            && self.place.is_some()
            && self.chosen.as_ref().is_some_and(|chosen| {
                !chosen.name.trim().is_empty()
                    && !chosen.folders.is_empty()
                    && chosen.folders.iter().all(|(_, folder)| folder.is_some())
                    && chosen.versions_to_keep > 0
            })
    }

    /// What is sent to set the plan up, if it can be.
    pub fn adoption(&self) -> Option<PlanAdoptionView> {
        if !self.can_adopt() {
            return None;
        }
        let (Some(place), Some(chosen)) = (&self.place, &self.chosen) else {
            return None;
        };
        Some(PlanAdoptionView {
            plan_id: chosen.found.plan_id,
            name: chosen.name.trim().to_string(),
            sources: chosen
                .folders
                .iter()
                .filter_map(|(name, folder)| {
                    folder.as_ref().map(|folder| SourceView {
                        name: name.clone(),
                        folder: folder.clone(),
                    })
                })
                .collect(),
            destinations: vec![place.destination()],
            options: PlanOptionsView {
                schedule: None,
                versions_to_keep: chosen.versions_to_keep,
                usb_trigger_mode: UsbTriggerModeView::default(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use api::ids::BackupPlanId;
    use api::views::BackupOnPlaceView;
    use uuid::Uuid;

    use super::*;

    fn found(name: Option<&str>, source_names: &[&str]) -> PlanOnPlaceView {
        PlanOnPlaceView {
            plan_id: BackupPlanId(Uuid::from_u128(77)),
            plan_name: name.map(str::to_string),
            versions_to_keep: Some(5),
            newest_backup: Some(BackupOnPlaceView {
                backed_up_at: "2026-05-12T08:00:00Z".parse().unwrap(),
                computer_name: Some("desktop".to_string()),
                source_names: source_names.iter().map(|name| name.to_string()).collect(),
            }),
            is_set_up_here: false,
        }
    }

    fn adoption_in_nas() -> Adoption {
        let mut adoption = Adoption::default();
        adoption.look_in_folder(PathBuf::from("/mnt/nas"));
        adoption.choose(found(Some("Photos"), &["photos", "documents"]));
        adoption
    }

    #[test]
    fn should_look_above_the_backup_folder_when_it_was_picked() {
        let mut adoption = Adoption::default();

        adoption.look_in_folder(PathBuf::from("/mnt/nas/lazymum"));

        assert_eq!(
            adoption.place,
            Some(AdoptionPlace::Folder(PathBuf::from("/mnt/nas")))
        );
    }

    #[test]
    fn should_take_the_name_versions_and_folders_from_the_backup() {
        let adoption = adoption_in_nas();

        let chosen = adoption.chosen.as_ref().unwrap();
        assert_eq!(chosen.name, "Photos");
        assert_eq!(chosen.versions_to_keep, 5);
        assert_eq!(
            chosen.folders,
            vec![
                ("photos".to_string(), None),
                ("documents".to_string(), None)
            ]
        );
    }

    #[test]
    fn should_set_up_only_once_every_folder_is_chosen() {
        let mut adoption = adoption_in_nas();
        adoption.choose_folder(0, PathBuf::from("/home/bob/Pictures"));
        assert!(!adoption.can_adopt());

        adoption.choose_folder(1, PathBuf::from("/home/bob/Documents"));

        assert!(adoption.can_adopt());
    }

    #[test]
    fn should_send_the_plan_with_its_folders_and_the_place_it_was_found_on() {
        let mut adoption = adoption_in_nas();
        adoption.choose_folder(0, PathBuf::from("/home/bob/Pictures"));
        adoption.choose_folder(1, PathBuf::from("/home/bob/Documents"));

        let sent = adoption.adoption().unwrap();

        assert_eq!(sent.plan_id, BackupPlanId(Uuid::from_u128(77)));
        assert_eq!(sent.name, "Photos");
        assert_eq!(
            sent.sources,
            vec![
                SourceView {
                    name: "photos".to_string(),
                    folder: PathBuf::from("/home/bob/Pictures"),
                },
                SourceView {
                    name: "documents".to_string(),
                    folder: PathBuf::from("/home/bob/Documents"),
                },
            ]
        );
        assert_eq!(
            sent.destinations,
            vec![DestinationChoiceView::NewFolder {
                path: PathBuf::from("/mnt/nas")
            }]
        );
        assert_eq!(sent.options.versions_to_keep, 5);
    }

    #[test]
    fn should_back_up_to_the_drive_itself_when_found_on_a_drive() {
        let mut adoption = Adoption::default();
        let drive = BackupPlaceId(Uuid::from_u128(7));
        adoption.look_on_drive(drive, PathBuf::from("/media/anna/STICK"));
        adoption.choose(found(Some("Photos"), &["photos"]));
        adoption.choose_folder(0, PathBuf::from("/home/bob/Pictures"));

        let sent = adoption.adoption().unwrap();

        assert_eq!(
            sent.destinations,
            vec![DestinationChoiceView::Place(DestinationView {
                place_id: drive,
                subfolder: None,
            })]
        );
    }

    #[test]
    fn should_not_set_up_a_plan_without_a_name() {
        let mut adoption = Adoption::default();
        adoption.look_in_folder(PathBuf::from("/mnt/nas"));
        adoption.choose(found(None, &["photos"]));
        adoption.choose_folder(0, PathBuf::from("/home/bob/Pictures"));

        assert!(!adoption.can_adopt());
    }
}
