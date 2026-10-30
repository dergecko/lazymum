//! The places a plan writes backups to.

use crate::absolute_path::AbsolutePath;
use crate::ids::BackupPlaceId;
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

    /// The folder this destination writes to, given the folder its place is found at.
    pub fn folder_in(&self, place_root: AbsolutePath) -> AbsolutePath {
        match &self.subfolder {
            Some(subfolder) => place_root.join(subfolder),
            None => place_root,
        }
    }
}

/// Where a plan backs up to, at least one destination and none twice, e.g. "NAS and USB stick".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destinations {
    destinations: Vec<Destination>,
}

/// Reasons a list of [`Destinations`] is invalid.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DestinationsError {
    /// A plan needs at least one destination.
    #[error("a plan needs at least one destination")]
    NoDestinations,
    /// The same destination is listed twice.
    #[error("a destination is listed twice")]
    DuplicateDestination(Destination),
}

impl Destinations {
    /// Validates the destinations.
    pub fn new(destinations: Vec<Destination>) -> Result<Self, DestinationsError> {
        validate_destinations(&destinations)?;
        Ok(Self { destinations })
    }

    /// The destinations in the order the user added them.
    pub fn list(&self) -> &[Destination] {
        &self.destinations
    }

    /// Whether one of the destinations is in the backup place `place_id`.
    pub fn targets_place(&self, place_id: BackupPlaceId) -> bool {
        self.destinations
            .iter()
            .any(|destination| destination.is_at(place_id))
    }
}

fn validate_destinations(destinations: &[Destination]) -> Result<(), DestinationsError> {
    if destinations.is_empty() {
        return Err(DestinationsError::NoDestinations);
    }
    for (index, destination) in destinations.iter().enumerate() {
        if destinations[index + 1..].contains(destination) {
            return Err(DestinationsError::DuplicateDestination(destination.clone()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{absolute_path, destination, place_id};
    use test_case::test_case;

    #[test]
    fn should_tell_whether_a_destination_is_in_a_place() {
        assert!(destination(1, Some("Backups")).is_at(place_id(1)));
        assert!(!destination(2, None).is_at(place_id(1)));
    }

    #[test_case(None, "/mnt/nas" ; "the place itself")]
    #[test_case(Some("anna"), "/mnt/nas/anna" ; "a folder inside the place")]
    fn should_find_the_folder_of_a_destination_below_its_place(
        subfolder: Option<&str>,
        expected: &str,
    ) {
        assert_eq!(
            destination(1, subfolder).folder_in(absolute_path("/mnt/nas")),
            absolute_path(expected)
        );
    }

    fn create(destinations: Vec<Destination>) -> Result<Destinations, DestinationsError> {
        Destinations::new(destinations)
    }

    #[test]
    fn should_keep_destinations_in_the_order_they_were_added() {
        let destinations =
            create(vec![destination(1, Some("backups")), destination(2, None)]).unwrap();

        assert_eq!(
            destinations.list(),
            [destination(1, Some("backups")), destination(2, None)]
        );
    }

    #[test]
    fn should_reject_no_destinations() {
        assert_eq!(create(Vec::new()), Err(DestinationsError::NoDestinations));
    }

    #[test]
    fn should_reject_destination_listed_twice() {
        assert_eq!(
            create(vec![
                destination(1, None),
                destination(2, None),
                destination(1, None)
            ]),
            Err(DestinationsError::DuplicateDestination(destination(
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
    fn should_tell_whether_one_writes_into_a_place() {
        let destinations = create(vec![destination(2, None), destination(1, None)]).unwrap();

        assert!(destinations.targets_place(place_id(1)));
        assert!(!destinations.targets_place(place_id(3)));
    }
}
