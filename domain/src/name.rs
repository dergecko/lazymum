//! User-chosen names for groups, plans and drives.

use std::fmt;

/// Longest allowed name, in characters.
pub const MAXIMUM_NAME_LENGTH: usize = 100;

/// A trimmed, non-empty name of at most [`MAXIMUM_NAME_LENGTH`] characters.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Name(String);

/// Reasons a text is not a valid [`Name`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NameError {
    /// Empty or only whitespace.
    #[error("name is empty")]
    Empty,
    /// Longer than [`MAXIMUM_NAME_LENGTH`] characters.
    #[error("name is longer than {MAXIMUM_NAME_LENGTH} characters")]
    TooLong,
}

impl Name {
    /// Trims surrounding whitespace and validates the result.
    pub fn new(text: &str) -> Result<Self, NameError> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(NameError::Empty);
        }
        if trimmed.chars().count() > MAXIMUM_NAME_LENGTH {
            return Err(NameError::TooLong);
        }
        Ok(Self(trimmed.to_string()))
    }

    /// The name as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Name {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_case::test_case;

    #[test_case("Photos", "Photos" ; "plain name")]
    #[test_case("  Family Photos \n", "Family Photos" ; "surrounding whitespace is trimmed")]
    #[test_case("Fotos für Oma", "Fotos für Oma" ; "non ascii characters")]
    fn should_accept_name(text: &str, expected: &str) {
        assert_eq!(Name::new(text).unwrap().as_str(), expected);
    }

    #[test_case("" ; "empty")]
    #[test_case("   \t " ; "only whitespace")]
    fn should_reject_empty_name(text: &str) {
        assert_eq!(Name::new(text), Err(NameError::Empty));
    }

    #[test]
    fn should_count_characters_not_bytes_for_maximum_length() {
        let longest = "ü".repeat(MAXIMUM_NAME_LENGTH);

        assert!(Name::new(&longest).is_ok());
        assert_eq!(Name::new(&format!("{longest}ü")), Err(NameError::TooLong));
    }
}
