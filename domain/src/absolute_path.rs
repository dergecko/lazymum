//! Folders on the user's machine, such as sources and local destinations.

use std::fmt;
use std::path::{Component, Path, PathBuf};

use crate::relative_path::RelativePath;

/// An absolute path without `..` components. Adapters canonicalize paths before creating one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AbsolutePath(PathBuf);

/// Reasons a path is not a valid [`AbsolutePath`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AbsolutePathError {
    /// The path is relative.
    #[error("`{0}` is not an absolute path")]
    NotAbsolute(PathBuf),
    /// The path contains `..`.
    #[error("`{0}` contains `..`")]
    ContainsParentComponent(PathBuf),
}

impl AbsolutePath {
    /// Validates the path.
    pub fn new(path: impl Into<PathBuf>) -> Result<Self, AbsolutePathError> {
        let path = path.into();
        if !path.is_absolute() {
            return Err(AbsolutePathError::NotAbsolute(path));
        }
        if path
            .components()
            .any(|component| component == Component::ParentDir)
        {
            return Err(AbsolutePathError::ContainsParentComponent(path));
        }
        // Rebuilding from components drops trailing separators, so equal folders compare equal.
        Ok(Self(path.components().collect()))
    }

    /// The path for passing to adapters.
    pub fn as_path(&self) -> &Path {
        &self.0
    }

    /// The path of `relative_path` inside this folder.
    pub fn join(&self, relative_path: &RelativePath) -> AbsolutePath {
        // A relative path has no `..` or root, so the result stays below this folder.
        let mut joined = self.0.clone();
        joined.extend(relative_path.components());
        AbsolutePath(joined)
    }

    /// Whether `other` is this folder or lies anywhere below it.
    pub fn contains(&self, other: &AbsolutePath) -> bool {
        other.0.starts_with(&self.0)
    }
}

impl fmt::Display for AbsolutePath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.display().fmt(formatter)
    }
}

/// Builds a platform-specific absolute path from a `/`-separated one, for tests.
#[cfg(test)]
pub(crate) fn absolute_path(unix_style_path: &str) -> AbsolutePath {
    let path = if cfg!(windows) {
        format!("C:{unix_style_path}")
    } else {
        unix_style_path.to_string()
    };
    AbsolutePath::new(path).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_case::test_case;

    #[test]
    fn should_reject_relative_path() {
        assert_eq!(
            AbsolutePath::new("photos/2026"),
            Err(AbsolutePathError::NotAbsolute(PathBuf::from("photos/2026")))
        );
    }

    #[test]
    fn should_reject_path_with_parent_component() {
        let path = absolute_path("/home").as_path().join("anna/../bob");

        assert_eq!(
            AbsolutePath::new(path.clone()),
            Err(AbsolutePathError::ContainsParentComponent(path))
        );
    }

    #[test]
    fn should_treat_trailing_separator_as_the_same_folder() {
        let with_separator =
            AbsolutePath::new(format!("{}/", absolute_path("/home/anna"))).unwrap();

        assert_eq!(with_separator, absolute_path("/home/anna"));
    }

    #[test_case("/home/anna", "/home/anna", true ; "same folder")]
    #[test_case("/home/anna", "/home/anna/photos/2026", true ; "folder below")]
    #[test_case("/home/anna/photos", "/home/anna", false ; "parent folder")]
    #[test_case("/home/anna", "/home/annabelle", false ; "sibling with the same prefix")]
    #[test_case("/home/anna", "/media/usb", false ; "unrelated folder")]
    fn should_tell_whether_folder_contains_path(folder: &str, other: &str, expected: bool) {
        assert_eq!(
            absolute_path(folder).contains(&absolute_path(other)),
            expected
        );
    }

    #[test]
    fn should_join_relative_path_below_the_folder() {
        let joined = absolute_path("/media/usb/lazymum")
            .join(&RelativePath::new("photos/2026/beach.jpg").unwrap());

        assert_eq!(
            joined,
            absolute_path("/media/usb/lazymum/photos/2026/beach.jpg")
        );
    }

    #[test]
    fn should_place_joined_path_inside_the_folder() {
        let folder = absolute_path("/media/usb");

        assert!(folder.contains(&folder.join(&RelativePath::new("a/b").unwrap())));
    }
}
