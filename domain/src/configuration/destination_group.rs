//! A named list of places backups are written to.

use crate::ids::{BackupPlaceId, DestinationGroupId};
use crate::name::Name;
use crate::relative_path::RelativePath;

/// Where a plan writes backups: a backup place and the folder inside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destination {
    /// The backup place.
    pub place_id: BackupPlaceId,
    /// Folder inside the place. `None` means the place itself.
    pub subfolder: Option<RelativePath>,
}

impl Destination {
    /// Whether this destination is in the backup place `place_id`.
    pub fn is_at(&self, place_id: BackupPlaceId) -> bool {
        self.place_id == place_id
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

    /// Whether the group writes into the backup place `place_id`.
    pub fn targets_place(&self, place_id: BackupPlaceId) -> bool {
        self.destinations
            .iter()
            .any(|destination| destination.is_at(place_id))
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
    use crate::test_support::{destination, place_id};
    use uuid::Uuid;

    #[test]
    fn should_tell_whether_a_destination_is_in_a_place() {
        assert!(destination(1, Some("Backups")).is_at(place_id(1)));
        assert!(!destination(2, None).is_at(place_id(1)));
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
        let group = create(vec![destination(1, Some("backups")), destination(2, None)]).unwrap();

        assert_eq!(
            group.destinations(),
            [destination(1, Some("backups")), destination(2, None)]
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
            create(vec![
                destination(1, None),
                destination(2, None),
                destination(1, None)
            ]),
            Err(DestinationGroupError::DuplicateDestination(destination(
                1, None
            )))
        );
    }

    #[test]
    fn should_allow_two_folders_in_the_same_place() {
        assert!(
            create(vec![
                destination(1, Some("anna")),
                destination(1, Some("bob"))
            ])
            .is_ok()
        );
    }

    #[test]
    fn should_keep_destinations_when_replacement_is_invalid() {
        let mut group = create(vec![destination(2, None)]).unwrap();

        let result = group.replace_destinations(Vec::new());

        assert_eq!(result, Err(DestinationGroupError::NoDestinations));
        assert_eq!(group.destinations(), [destination(2, None)]);
    }

    #[test]
    fn should_tell_whether_group_writes_into_a_place() {
        let group = create(vec![destination(2, None), destination(1, None)]).unwrap();

        assert!(group.targets_place(place_id(1)));
        assert!(!group.targets_place(place_id(3)));
    }
}
