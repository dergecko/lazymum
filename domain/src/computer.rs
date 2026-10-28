//! The computers backing up to one place, told apart so each can sync from the others.

use crate::ids::ComputerId;
use crate::name::Name;

/// Name of a computer whose operating system gives it none that is valid.
const UNNAMED_COMPUTER: &str = "Computer";

/// A computer that backs up, as written into its snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Computer {
    /// Stays the same when the computer is renamed.
    pub id: ComputerId,
    /// Shown to the user, e.g. "Desktop backed up newer files".
    pub name: Name,
}

impl Computer {
    /// A computer named after its host name, or "Computer" if it has no valid one.
    pub fn named_after_host(id: ComputerId, host_name: Option<&str>) -> Self {
        let name = host_name
            .and_then(|host_name| Name::new(host_name).ok())
            .unwrap_or_else(|| Name::new(UNNAMED_COMPUTER).expect("the fallback is a valid name"));
        Self { id, name }
    }
}

#[cfg(test)]
mod tests {
    use test_case::test_case;
    use uuid::Uuid;

    use super::*;

    #[test_case(Some("desktop"), "desktop" ; "a host name")]
    #[test_case(Some("  laptop\n"), "laptop" ; "surrounding whitespace")]
    #[test_case(Some(" "), "Computer" ; "a blank host name")]
    #[test_case(None, "Computer" ; "no host name")]
    fn should_name_the_computer_after_its_host(host_name: Option<&str>, expected: &str) {
        let computer = Computer::named_after_host(ComputerId::from_uuid(Uuid::nil()), host_name);

        assert_eq!(computer.name.as_str(), expected);
    }
}
