//! Location of a file inside a source folder or snapshot, independent of the operating system.

use std::fmt;
use std::path::Path;

/// A normalized relative path with `/` separators and no `.` or `..` components.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RelativePath(String);

/// Reasons a text is not a valid [`RelativePath`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RelativePathError {
    /// The path is empty.
    #[error("relative path is empty")]
    Empty,
    /// The path starts at the root.
    #[error("`{0}` is absolute")]
    Absolute(String),
    /// The path has an empty, `.` or `..` component.
    #[error("`{0}` has an empty, `.` or `..` component")]
    InvalidComponent(String),
}

impl RelativePath {
    /// Validates a `/`-separated path. Adapters build it from operating system path components.
    pub fn new(path: &str) -> Result<Self, RelativePathError> {
        if path.is_empty() {
            return Err(RelativePathError::Empty);
        }
        if path.starts_with('/') {
            return Err(RelativePathError::Absolute(path.to_string()));
        }
        let has_invalid_component = path
            .split('/')
            .any(|component| matches!(component, "" | "." | ".."));
        if has_invalid_component {
            return Err(RelativePathError::InvalidComponent(path.to_string()));
        }
        Ok(Self(path.to_string()))
    }

    /// Joins the components of an operating system path with `/`. Names that aren't valid Unicode are lossily converted.
    pub fn from_path(path: &Path) -> Result<Self, RelativePathError> {
        let components: Vec<String> = path
            .components()
            .map(|component| component.as_os_str().to_string_lossy().into_owned())
            .collect();
        Self::new(&components.join("/"))
    }

    /// The path components in order.
    pub fn components(&self) -> impl Iterator<Item = &str> {
        self.0.split('/')
    }

    /// This path followed by `other`.
    pub fn join(&self, other: &RelativePath) -> RelativePath {
        // Both sides are valid, so the joined text is valid too.
        RelativePath(format!("{}/{}", self.0, other.0))
    }

    /// The rest of this path below `prefix`, `None` when it isn't below it.
    pub fn strip_prefix(&self, prefix: &RelativePath) -> Option<RelativePath> {
        let rest = self.0.strip_prefix(&prefix.0)?.strip_prefix('/')?;
        Some(RelativePath(rest.to_string()))
    }

    /// The path as `/`-separated text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RelativePath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_case::test_case;

    #[test]
    fn should_join_the_components_of_an_operating_system_path() {
        let path: std::path::PathBuf = ["photos", "2026", "beach.jpg"].iter().collect();

        assert_eq!(
            RelativePath::from_path(&path).unwrap().as_str(),
            "photos/2026/beach.jpg"
        );
    }

    #[test]
    fn should_reject_an_empty_operating_system_path() {
        assert_eq!(
            RelativePath::from_path(Path::new("")),
            Err(RelativePathError::Empty)
        );
    }

    #[test_case("notes.txt" ; "single file name")]
    #[test_case("photos/2026/beach.jpg" ; "nested path")]
    #[test_case(r"odd\name.txt" ; "backslash inside a file name")]
    #[test_case(".hidden/.config" ; "hidden names")]
    fn should_accept_valid_relative_path(path: &str) {
        assert_eq!(RelativePath::new(path).unwrap().as_str(), path);
    }

    #[test]
    fn should_reject_empty_path() {
        assert_eq!(RelativePath::new(""), Err(RelativePathError::Empty));
    }

    #[test]
    fn should_reject_absolute_path() {
        assert_eq!(
            RelativePath::new("/etc/passwd"),
            Err(RelativePathError::Absolute("/etc/passwd".to_string()))
        );
    }

    #[test_case("photos/../secrets" ; "parent component")]
    #[test_case("./photos" ; "current directory component")]
    #[test_case("photos//beach.jpg" ; "empty component")]
    #[test_case("photos/" ; "trailing separator")]
    fn should_reject_invalid_component(path: &str) {
        assert_eq!(
            RelativePath::new(path),
            Err(RelativePathError::InvalidComponent(path.to_string()))
        );
    }

    #[test]
    fn should_join_another_relative_path() {
        let joined = RelativePath::new("home/anna")
            .unwrap()
            .join(&RelativePath::new("photos/beach.jpg").unwrap());

        assert_eq!(joined.as_str(), "home/anna/photos/beach.jpg");
    }

    #[test_case("photos/beach.jpg", Some("beach.jpg") ; "a file below the prefix")]
    #[test_case("photos/2026/beach.jpg", Some("2026/beach.jpg") ; "a nested file")]
    #[test_case("photos", None ; "the prefix itself")]
    #[test_case("photos-old/beach.jpg", None ; "a sibling that starts like the prefix")]
    #[test_case("music/song.mp3", None ; "another folder")]
    fn should_strip_a_prefix(path: &str, expected: Option<&str>) {
        let stripped = RelativePath::new(path)
            .unwrap()
            .strip_prefix(&RelativePath::new("photos").unwrap());

        assert_eq!(stripped.as_ref().map(RelativePath::as_str), expected);
    }

    #[test]
    fn should_split_into_components() {
        let path = RelativePath::new("photos/2026/beach.jpg").unwrap();

        assert_eq!(
            path.components().collect::<Vec<_>>(),
            vec!["photos", "2026", "beach.jpg"]
        );
    }
}
