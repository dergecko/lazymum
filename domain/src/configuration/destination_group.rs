//! A named list of places backups are written to.

use crate::absolute_path::AbsolutePath;
use crate::ids::{DestinationGroupId, DeviceId};
use crate::name::Name;
use crate::relative_path::RelativePath;

/// A place backups are written to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    /// A folder on a local disk or a mounted network share.
    LocalFolder {
        /// The folder.
        path: AbsolutePath,
    },
    /// A registered USB drive, found by its marker file wherever it is mounted.
    UsbDrive {
        /// The drive.
        device_id: DeviceId,
        /// Folder on the drive. `None` means the drive's root.
        subfolder: Option<RelativePath>,
    },
}

impl Destination {
    /// Whether this destination is on the registered drive `device_id`.
    pub fn is_on_drive(&self, device_id: DeviceId) -> bool {
        matches!(self, Destination::UsbDrive { device_id: on, .. } if *on == device_id)
    }
}

/// Places a plan backs up to, e.g. "NAS and USB stick".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DestinationGroup {
    id: DestinationGroupId,
    name: Name,
    destinations: Vec<Destination>,
}

/// Reasons the destinations of a [`DestinationGroup`] are invalid.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DestinationGroupError {
    /// A group needs at least one destination.
    #[error("a destination group needs at least one destination")]
    NoDestinations,
    /// The same destination is listed twice.
    #[error("a destination is listed twice")]
    DuplicateDestination(Destination),
}

impl DestinationGroup {
    /// Creates a group after validating its destinations.
    pub fn new(
        id: DestinationGroupId,
        name: Name,
        destinations: Vec<Destination>,
    ) -> Result<Self, DestinationGroupError> {
        validate_destinations(&destinations)?;
        Ok(Self {
            id,
            name,
            destinations,
        })
    }

    /// The group's id.
    pub fn id(&self) -> DestinationGroupId {
        self.id
    }

    /// The group's name.
    pub fn name(&self) -> &Name {
        &self.name
    }

    /// The destinations in the order the user added them.
    pub fn destinations(&self) -> &[Destination] {
        &self.destinations
    }

    /// Changes the name.
    pub fn rename(&mut self, name: Name) {
        self.name = name;
    }

    /// Replaces all destinations, leaving the group unchanged when the new ones are invalid.
    pub fn replace_destinations(
        &mut self,
        destinations: Vec<Destination>,
    ) -> Result<(), DestinationGroupError> {
        validate_destinations(&destinations)?;
        self.destinations = destinations;
        Ok(())
    }

    /// Whether the group writes to the given USB drive.
    pub fn targets_device(&self, device_id: DeviceId) -> bool {
        self.destinations.iter().any(|destination| {
            matches!(destination, Destination::UsbDrive { device_id: targeted, .. } if *targeted == device_id)
        })
    }
}

fn validate_destinations(destinations: &[Destination]) -> Result<(), DestinationGroupError> {
    if destinations.is_empty() {
        return Err(DestinationGroupError::NoDestinations);
    }
    for (index, destination) in destinations.iter().enumerate() {
        if destinations[index + 1..].contains(destination) {
            return Err(DestinationGroupError::DuplicateDestination(
                destination.clone(),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{local_folder, relative_path};
    use uuid::Uuid;

    fn device(number: u128) -> DeviceId {
        DeviceId::from_uuid(Uuid::from_u128(number))
    }

    #[test]
    fn should_tell_whether_a_destination_is_on_a_drive() {
        assert!(usb(1, Some("Backups")).is_on_drive(device(1)));
        assert!(!usb(2, None).is_on_drive(device(1)));
        assert!(!local_folder("/mnt/nas").is_on_drive(device(1)));
    }

    fn usb(number: u128, subfolder: Option<&str>) -> Destination {
        Destination::UsbDrive {
            device_id: device(number),
            subfolder: subfolder.map(relative_path),
        }
    }

    fn create(destinations: Vec<Destination>) -> Result<DestinationGroup, DestinationGroupError> {
        DestinationGroup::new(
            DestinationGroupId::from_uuid(Uuid::nil()),
            Name::new("NAS and USB stick").unwrap(),
            destinations,
        )
    }

    #[test]
    fn should_keep_destinations_in_the_order_they_were_added() {
        let group = create(vec![usb(1, Some("backups")), local_folder("/mnt/nas")]).unwrap();

        assert_eq!(
            group.destinations(),
            [usb(1, Some("backups")), local_folder("/mnt/nas")]
        );
    }

    #[test]
    fn should_reject_group_without_destinations() {
        assert_eq!(
            create(Vec::new()),
            Err(DestinationGroupError::NoDestinations)
        );
    }

    #[test]
    fn should_reject_destination_listed_twice() {
        assert_eq!(
            create(vec![usb(1, None), local_folder("/mnt/nas"), usb(1, None)]),
            Err(DestinationGroupError::DuplicateDestination(usb(1, None)))
        );
    }

    #[test]
    fn should_allow_two_folders_on_the_same_usb_drive() {
        assert!(create(vec![usb(1, Some("anna")), usb(1, Some("bob"))]).is_ok());
    }

    #[test]
    fn should_keep_destinations_when_replacement_is_invalid() {
        let mut group = create(vec![local_folder("/mnt/nas")]).unwrap();

        let result = group.replace_destinations(Vec::new());

        assert_eq!(result, Err(DestinationGroupError::NoDestinations));
        assert_eq!(group.destinations(), [local_folder("/mnt/nas")]);
    }

    #[test]
    fn should_tell_whether_group_targets_usb_drive() {
        let group = create(vec![local_folder("/mnt/nas"), usb(1, None)]).unwrap();

        assert!(group.targets_device(device(1)));
        assert!(!group.targets_device(device(2)));
    }
}
