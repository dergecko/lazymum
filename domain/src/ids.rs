//! Typed identifiers, so ids of different entities can't be mixed up.

use std::fmt;
use std::str::FromStr;

use uuid::Uuid;

/// The text is not a UUID.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a valid id")]
pub struct InvalidId(pub String);

macro_rules! define_id {
    ($(#[$documentation:meta])* $name:ident) => {
        $(#[$documentation])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(Uuid);

        impl $name {
            /// Wraps a UUID created by the `IdGenerator` port or read from storage.
            pub fn from_uuid(uuid: Uuid) -> Self {
                Self(uuid)
            }

            /// The underlying UUID.
            pub fn as_uuid(&self) -> Uuid {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.hyphenated().fmt(formatter)
            }
        }

        impl FromStr for $name {
            type Err = InvalidId;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                Uuid::parse_str(text.trim())
                    .map(Self)
                    .map_err(|_| InvalidId(text.to_string()))
            }
        }
    };
}

define_id!(
    /// Identifies a source group.
    SourceGroupId
);
define_id!(
    /// Identifies a destination group.
    DestinationGroupId
);
define_id!(
    /// Identifies a backup plan.
    BackupPlanId
);
define_id!(
    /// Identifies a computer that backs up, created once and kept by that computer.
    ComputerId
);
define_id!(
    /// Identifies a backup place. A drive keeps it in its marker file.
    BackupPlaceId
);
define_id!(
    /// Identifies one entry of the backup history.
    ExecutionRecordId
);

#[cfg(test)]
mod tests {
    use super::*;
    use test_case::test_case;

    const TEXT: &str = "67e55044-10b1-426f-9247-bb680e5fe0c8";

    #[test]
    fn should_display_as_hyphenated_lowercase_uuid() {
        let id = BackupPlaceId::from_uuid(Uuid::parse_str(TEXT).unwrap());

        assert_eq!(id.to_string(), TEXT);
    }

    #[test_case(TEXT ; "lowercase")]
    #[test_case("67E55044-10B1-426F-9247-BB680E5FE0C8" ; "uppercase")]
    #[test_case(" 67e55044-10b1-426f-9247-bb680e5fe0c8\n" ; "surrounding whitespace")]
    fn should_parse_uuid_text(text: &str) {
        let id: BackupPlaceId = text.parse().unwrap();

        assert_eq!(id.to_string(), TEXT);
    }

    #[test_case("" ; "empty")]
    #[test_case("not-an-id" ; "random text")]
    #[test_case("67e55044-10b1-426f-9247" ; "truncated uuid")]
    fn should_reject_text_that_is_not_a_uuid(text: &str) {
        assert_eq!(
            text.parse::<BackupPlanId>(),
            Err(InvalidId(text.to_string()))
        );
    }
}
