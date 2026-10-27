//! A place backups are written to, like a folder or a registered USB drive.

use crate::absolute_path::AbsolutePath;
use crate::ids::BackupPlaceId;
use crate::name::Name;
use crate::relative_path::RelativePath;

/// What kind of place it is and how it is reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceKind {
    /// A folder on a local disk or a mounted network share.
    Folder {
        /// The folder.
        path: AbsolutePath,
    },
    /// A USB drive, recognized by the place id in its marker file wherever it is mounted.
    UsbDrive,
}

/// A place backups are written to, named by the user and referred to by plans through its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupPlace {
    id: BackupPlaceId,
    name: Name,
    kind: PlaceKind,
}

/// Reasons a change to a [`BackupPlace`] is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BackupPlaceError {
    /// Only a folder can be moved, a drive is found wherever it is plugged in.
    #[error("only a folder can be moved")]
    NotAFolder,
}

impl BackupPlace {
    /// Creates a place.
    pub fn new(id: BackupPlaceId, name: Name, kind: PlaceKind) -> Self {
        Self { id, name, kind }
    }

    /// The id plans refer to it by.
    pub fn id(&self) -> BackupPlaceId {
        self.id
    }

    /// The name shown to the user, e.g. "Blue USB stick".
    pub fn name(&self) -> &Name {
        &self.name
    }

    /// What kind of place it is.
    pub fn kind(&self) -> &PlaceKind {
        &self.kind
    }

    /// Whether it is a USB drive.
    pub fn is_usb_drive(&self) -> bool {
        self.kind == PlaceKind::UsbDrive
    }

    /// The folder a destination in this place writes to, if the place is a folder.
    ///
    /// A drive has no fixed folder, it is found when it is plugged in.
    pub fn local_folder(&self, subfolder: Option<&RelativePath>) -> Option<AbsolutePath> {
        match &self.kind {
            PlaceKind::Folder { path } => Some(match subfolder {
                Some(subfolder) => path.join(subfolder),
                None => path.clone(),
            }),
            PlaceKind::UsbDrive => None,
        }
    }

    /// Changes the name.
    pub fn rename(&mut self, name: Name) {
        self.name = name;
    }

    /// Points a folder place at another folder.
    pub fn move_to(&mut self, path: AbsolutePath) -> Result<(), BackupPlaceError> {
        match &mut self.kind {
            PlaceKind::Folder { path: current } => {
                *current = path;
                Ok(())
            }
            PlaceKind::UsbDrive => Err(BackupPlaceError::NotAFolder),
        }
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::test_support::absolute_path;

    fn place(kind: PlaceKind) -> BackupPlace {
        BackupPlace::new(
            BackupPlaceId::from_uuid(Uuid::nil()),
            Name::new("NAS").unwrap(),
            kind,
        )
    }

    #[test]
    fn should_follow_a_changed_name() {
        let mut place = place(PlaceKind::UsbDrive);

        place.rename(Name::new("Photos stick").unwrap());

        assert_eq!(place.name().as_str(), "Photos stick");
    }

    #[test]
    fn should_move_a_folder_place_to_another_folder() {
        let mut place = place(PlaceKind::Folder {
            path: absolute_path("/mnt/nas"),
        });

        place.move_to(absolute_path("/mnt/backups")).unwrap();

        assert_eq!(
            place.kind(),
            &PlaceKind::Folder {
                path: absolute_path("/mnt/backups")
            }
        );
    }

    #[test]
    fn should_find_the_local_folder_of_a_destination_in_a_folder_place() {
        let nas = place(PlaceKind::Folder {
            path: absolute_path("/mnt/nas"),
        });

        assert_eq!(nas.local_folder(None), Some(absolute_path("/mnt/nas")));
        assert_eq!(
            nas.local_folder(Some(&RelativePath::new("anna").unwrap())),
            Some(absolute_path("/mnt/nas/anna"))
        );
        assert_eq!(place(PlaceKind::UsbDrive).local_folder(None), None);
    }

    #[test]
    fn should_refuse_to_move_a_drive() {
        let mut place = place(PlaceKind::UsbDrive);

        let result = place.move_to(absolute_path("/mnt/backups"));

        assert_eq!(result, Err(BackupPlaceError::NotAFolder));
        assert!(place.is_usb_drive());
    }
}
