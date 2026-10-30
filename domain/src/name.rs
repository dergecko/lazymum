//! User-chosen names for plans and backup places.

use std::fmt;

use crate::absolute_path::AbsolutePath;

/// Longest allowed name, in characters.
pub const MAXIMUM_NAME_LENGTH: usize = 100;

/// Highest number appended to a taken name before giving up.
const HIGHEST_NUMBER: u32 = 999;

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

/// Every numbered variant of a name is taken. Holds the name without a number.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("every numbered variant of `{0}` is taken")]
pub struct EveryNumberTaken(pub Name);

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

    /// Whether both names count as the same, which ignores case.
    pub fn is_same_as(&self, other: &Name) -> bool {
        self.case_insensitive_key() == other.case_insensitive_key()
    }

    /// The name in lower case, for sorting regardless of case.
    pub fn case_insensitive_key(&self) -> String {
        self.0.to_lowercase()
    }

    /// The folder's own name, numbered " 2", " 3"… while it is among `taken`, e.g. `Backups 2`.
    ///
    /// A folder without a usable name, like the root of a drive, is named after its whole path.
    pub fn for_folder(folder: &AbsolutePath, taken: &[Name]) -> Result<Name, EveryNumberTaken> {
        let whole_path = folder.as_path().display().to_string();
        let folder_name = folder
            .as_path()
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        let base = folder_name
            .into_iter()
            .chain(std::iter::once(whole_path))
            .find_map(|text| {
                Name::new(&text.chars().take(MAXIMUM_NAME_LENGTH).collect::<String>()).ok()
            })
            .expect("an absolute path is never blank");
        base.with_free_number("", taken)
    }

    /// `<name><suffix>` that is not among `taken`, numbered " 2", " 3"… if needed.
    ///
    /// The name is shortened so that the suffix and the highest number still fit.
    pub fn with_free_number(&self, suffix: &str, taken: &[Name]) -> Result<Name, EveryNumberTaken> {
        let room_for_number = format!(" {HIGHEST_NUMBER}").len();
        let shortened: String = self
            .0
            .chars()
            .take(MAXIMUM_NAME_LENGTH - suffix.chars().count() - room_for_number)
            .collect();
        let base = format!("{}{suffix}", shortened.trim_end());
        let valid =
            |text: &str| Name::new(text).expect("a shortened name with suffix and number fits");
        std::iter::once(base.clone())
            .chain((2..=HIGHEST_NUMBER).map(|number| format!("{base} {number}")))
            .map(|candidate| valid(&candidate))
            .find(|candidate| !taken.iter().any(|name| name.is_same_as(candidate)))
            .ok_or_else(|| EveryNumberTaken(valid(&base)))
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
    use crate::test_support::absolute_path;
    use test_case::test_case;

    fn name(text: &str) -> Name {
        Name::new(text).unwrap()
    }

    fn names(texts: &[&str]) -> Vec<Name> {
        texts.iter().map(|text| name(text)).collect()
    }

    #[test_case("Photos", "photos", true ; "different case")]
    #[test_case("Fotos für Oma", "FOTOS FÜR OMA", true ; "letters beyond ascii")]
    #[test_case("Photos", "Photos 2", false ; "different names")]
    fn should_compare_names_ignoring_case(first: &str, second: &str, expected: bool) {
        assert_eq!(name(first).is_same_as(&name(second)), expected);
    }

    #[test_case(&[], "Photos (folders)" ; "nothing taken")]
    #[test_case(&["Photos (folders)"], "Photos (folders) 2" ; "the plain name taken")]
    #[test_case(&["PHOTOS (FOLDERS)"], "Photos (folders) 2" ; "taken in another case")]
    #[test_case(&["Photos (folders)", "Photos (folders) 2"], "Photos (folders) 3" ; "the first free number")]
    fn should_number_a_name_while_it_is_taken(taken: &[&str], expected: &str) {
        let free = name("Photos").with_free_number(" (folders)", &names(taken));

        assert_eq!(free, Ok(name(expected)));
    }

    #[test]
    fn should_shorten_a_long_name_so_suffix_and_number_fit() {
        let long = name(&"x".repeat(MAXIMUM_NAME_LENGTH));

        let free = long.with_free_number(" (folders)", &[]).unwrap();

        assert!(free.as_str().ends_with(" (folders)"));
        assert_eq!(
            free.as_str().chars().count(),
            MAXIMUM_NAME_LENGTH - " 999".len()
        );
    }

    #[test]
    fn should_give_up_when_every_number_is_taken() {
        let mut taken = names(&["Photos (folders)"]);
        taken
            .extend((2..=HIGHEST_NUMBER).map(|number| name(&format!("Photos (folders) {number}"))));

        let free = name("Photos").with_free_number(" (folders)", &taken);

        assert_eq!(free, Err(EveryNumberTaken(name("Photos (folders)"))));
    }

    #[test_case(&[], "backups" ; "the folder's own name")]
    #[test_case(&["Backups"], "backups 2" ; "numbered while taken")]
    fn should_name_a_place_after_its_folder(taken: &[&str], expected: &str) {
        let named = Name::for_folder(&absolute_path("/mnt/backups"), &names(taken));

        assert_eq!(named, Ok(name(expected)));
    }

    #[test]
    fn should_name_the_root_of_a_drive_after_its_whole_path() {
        let root = absolute_path("/");

        let named = Name::for_folder(&root, &[]).unwrap();

        assert_eq!(named.as_str(), root.as_path().display().to_string());
    }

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
