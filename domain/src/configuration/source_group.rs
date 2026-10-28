//! A named list of folders that are backed up together.

use std::fmt;

use crate::absolute_path::AbsolutePath;
use crate::ids::SourceGroupId;
use crate::name::Name;
use crate::relative_path::RelativePath;
use crate::snapshot::plan_folder::{free_folder_name, safe_folder_name};

/// Folder name for a source that is a whole root, such as `/`.
const ROOT_SOURCE_NAME: &str = "root";

/// Folders backed up together, e.g. "Documents and Photos".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceGroup {
    id: SourceGroupId,
    name: Name,
    sources: Vec<Source>,
}

/// A folder of a source group and the name its files are stored under in a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// The name inside the snapshot, the same on every computer that backs up the plan.
    pub name: SourceName,
    /// Where the files are on this computer.
    pub folder: AbsolutePath,
}

/// A source's folder name inside a snapshot, safe on Windows, FAT and exFAT.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceName(String);

/// A text that is not a valid [`SourceName`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` can't be the folder name of a source")]
pub struct InvalidSourceName(pub String);

/// Reasons the sources of a [`SourceGroup`] are invalid.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SourceGroupError {
    /// A group needs at least one folder.
    #[error("a source group needs at least one folder")]
    NoSourceFolders,
    /// The same folder is listed twice.
    #[error("`{0}` is listed twice")]
    DuplicateSourceFolder(AbsolutePath),
    /// One folder lies inside another, so its files would be backed up twice.
    #[error("`{inner}` lies inside `{outer}`")]
    NestedSourceFolder {
        /// The containing folder.
        outer: AbsolutePath,
        /// The folder inside it.
        inner: AbsolutePath,
    },
    /// Two sources would be stored in the same folder of a snapshot.
    #[error("two sources are named `{0}`")]
    DuplicateSourceName(SourceName),
}

impl SourceName {
    /// Validates a name that was stored or read from a backup, which must already be safe.
    pub fn new(text: &str) -> Result<Self, InvalidSourceName> {
        if text.is_empty() || safe_folder_name(text) != text {
            return Err(InvalidSourceName(text.to_string()));
        }
        Ok(Self(text.to_string()))
    }

    /// The name after the folder's own name, numbered " 2", " 3"… while it is among `taken`.
    pub fn for_folder(folder: &AbsolutePath, taken: &[SourceName]) -> Self {
        let own_name = folder
            .without_root()
            .and_then(|path| path.components().last().map(str::to_string))
            .unwrap_or_else(|| ROOT_SOURCE_NAME.to_string());
        let taken: Vec<String> = taken.iter().map(|name| name.0.clone()).collect();
        Self(free_folder_name(&own_name, &taken))
    }

    /// The name as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The folder inside a snapshot that holds this source's files.
    pub fn as_folder(&self) -> RelativePath {
        RelativePath::new(&self.0).expect("a source name is a single, valid folder name")
    }

    fn is_same_as(&self, other: &SourceName) -> bool {
        self.0.to_lowercase() == other.0.to_lowercase()
    }
}

impl fmt::Display for SourceName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl SourceGroup {
    /// Creates a group after validating its folders, naming each source after its folder.
    pub fn new(
        id: SourceGroupId,
        name: Name,
        source_folders: Vec<AbsolutePath>,
    ) -> Result<Self, SourceGroupError> {
        validate_source_folders(&source_folders)?;
        Ok(Self {
            id,
            name,
            sources: name_sources(source_folders, &[]),
        })
    }

    /// Creates a group whose sources already have names, e.g. stored ones or those of a backup.
    pub fn with_sources(
        id: SourceGroupId,
        name: Name,
        sources: Vec<Source>,
    ) -> Result<Self, SourceGroupError> {
        validate_sources(&sources)?;
        Ok(Self { id, name, sources })
    }

    /// The group's id.
    pub fn id(&self) -> SourceGroupId {
        self.id
    }

    /// The group's name.
    pub fn name(&self) -> &Name {
        &self.name
    }

    /// The sources in the order the user added them.
    pub fn sources(&self) -> &[Source] {
        &self.sources
    }

    /// The folders in the order the user added them.
    pub fn source_folders(&self) -> Vec<AbsolutePath> {
        self.sources
            .iter()
            .map(|source| source.folder.clone())
            .collect()
    }

    /// Changes the name.
    pub fn rename(&mut self, name: Name) {
        self.name = name;
    }

    /// Replaces all folders, leaving the group unchanged when the new folders are invalid.
    ///
    /// A folder that stays keeps its name, so its files stay in the same snapshot folder.
    pub fn replace_source_folders(
        &mut self,
        source_folders: Vec<AbsolutePath>,
    ) -> Result<(), SourceGroupError> {
        validate_source_folders(&source_folders)?;
        self.sources = name_sources(source_folders, &self.sources);
        Ok(())
    }
}

/// Names each folder, keeping the name it has among `previous` and giving new folders free names.
fn name_sources(source_folders: Vec<AbsolutePath>, previous: &[Source]) -> Vec<Source> {
    let kept_name = |folder: &AbsolutePath| {
        previous
            .iter()
            .find(|source| &source.folder == folder)
            .map(|source| source.name.clone())
    };
    let mut taken: Vec<SourceName> = source_folders.iter().filter_map(kept_name).collect();
    source_folders
        .into_iter()
        .map(|folder| {
            let name = kept_name(&folder).unwrap_or_else(|| {
                let name = SourceName::for_folder(&folder, &taken);
                taken.push(name.clone());
                name
            });
            Source { name, folder }
        })
        .collect()
}

fn validate_sources(sources: &[Source]) -> Result<(), SourceGroupError> {
    let folders: Vec<AbsolutePath> = sources.iter().map(|source| source.folder.clone()).collect();
    validate_source_folders(&folders)?;
    for (index, source) in sources.iter().enumerate() {
        if sources[..index]
            .iter()
            .any(|earlier| earlier.name.is_same_as(&source.name))
        {
            return Err(SourceGroupError::DuplicateSourceName(source.name.clone()));
        }
    }
    Ok(())
}

fn validate_source_folders(source_folders: &[AbsolutePath]) -> Result<(), SourceGroupError> {
    if source_folders.is_empty() {
        return Err(SourceGroupError::NoSourceFolders);
    }
    for (index, folder) in source_folders.iter().enumerate() {
        for other in &source_folders[index + 1..] {
            if folder == other {
                return Err(SourceGroupError::DuplicateSourceFolder(folder.clone()));
            }
            let (outer, inner) = if folder.contains(other) {
                (folder, other)
            } else if other.contains(folder) {
                (other, folder)
            } else {
                continue;
            };
            return Err(SourceGroupError::NestedSourceFolder {
                outer: outer.clone(),
                inner: inner.clone(),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::absolute_path;
    use test_case::test_case;
    use uuid::Uuid;

    fn folders(paths: &[&str]) -> Vec<AbsolutePath> {
        paths.iter().map(|path| absolute_path(path)).collect()
    }

    fn create(paths: &[&str]) -> Result<SourceGroup, SourceGroupError> {
        SourceGroup::new(
            SourceGroupId::from_uuid(Uuid::nil()),
            Name::new("Documents").unwrap(),
            folders(paths),
        )
    }

    #[test]
    fn should_keep_folders_in_the_order_they_were_added() {
        let group = create(&["/home/anna/photos", "/home/anna/documents"]).unwrap();

        assert_eq!(
            group.source_folders(),
            folders(&["/home/anna/photos", "/home/anna/documents"])
        );
    }

    #[test]
    fn should_reject_group_without_folders() {
        assert_eq!(create(&[]), Err(SourceGroupError::NoSourceFolders));
    }

    #[test]
    fn should_reject_folder_listed_twice() {
        assert_eq!(
            create(&["/home/anna/photos", "/home/anna/photos"]),
            Err(SourceGroupError::DuplicateSourceFolder(absolute_path(
                "/home/anna/photos"
            )))
        );
    }

    #[test]
    fn should_reject_folder_inside_another_folder_of_the_group() {
        assert_eq!(
            create(&["/home/anna/photos/2026", "/home/anna"]),
            Err(SourceGroupError::NestedSourceFolder {
                outer: absolute_path("/home/anna"),
                inner: absolute_path("/home/anna/photos/2026"),
            })
        );
    }

    #[test]
    fn should_replace_folders() {
        let mut group = create(&["/home/anna/photos"]).unwrap();

        group
            .replace_source_folders(folders(&["/home/anna/music"]))
            .unwrap();

        assert_eq!(group.source_folders(), folders(&["/home/anna/music"]));
    }

    #[test]
    fn should_keep_folders_when_replacement_is_invalid() {
        let mut group = create(&["/home/anna/photos"]).unwrap();

        let result = group.replace_source_folders(Vec::new());

        assert_eq!(result, Err(SourceGroupError::NoSourceFolders));
        assert_eq!(group.source_folders(), folders(&["/home/anna/photos"]));
    }

    fn source_name(text: &str) -> SourceName {
        SourceName::new(text).unwrap()
    }

    fn names(group: &SourceGroup) -> Vec<&str> {
        group
            .sources()
            .iter()
            .map(|source| source.name.as_str())
            .collect()
    }

    #[test]
    fn should_name_each_source_after_its_folder() {
        let group = create(&["/home/anna/photos", "/home/anna/documents"]).unwrap();

        assert_eq!(names(&group), ["photos", "documents"]);
    }

    #[test]
    fn should_number_sources_whose_folders_share_a_name() {
        let group = create(&["/home/anna/photos", "/mnt/old/Photos", "/mnt/new/photos"]).unwrap();

        assert_eq!(names(&group), ["photos", "Photos 2", "photos 3"]);
    }

    #[test]
    fn should_name_a_root_source_root() {
        let group = create(&["/"]).unwrap();

        assert_eq!(names(&group), ["root"]);
    }

    #[test_case("photos" ; "a plain name")]
    #[test_case("Fotos für Oma" ; "letters beyond ascii")]
    fn should_accept_a_safe_source_name(text: &str) {
        assert_eq!(source_name(text).as_str(), text);
    }

    #[test_case("" ; "empty")]
    #[test_case("a/b" ; "a path")]
    #[test_case("CON" ; "a reserved name")]
    #[test_case("photos." ; "a trailing dot")]
    fn should_reject_a_source_name_that_is_not_a_safe_folder_name(text: &str) {
        assert_eq!(
            SourceName::new(text),
            Err(InvalidSourceName(text.to_string()))
        );
    }

    #[test]
    fn should_keep_the_names_of_folders_that_stay() {
        let mut group = SourceGroup::with_sources(
            SourceGroupId::from_uuid(Uuid::nil()),
            Name::new("Documents").unwrap(),
            vec![Source {
                name: source_name("Pictures"),
                folder: absolute_path("/home/anna/photos"),
            }],
        )
        .unwrap();

        group
            .replace_source_folders(folders(&["/home/anna/Pictures", "/home/anna/photos"]))
            .unwrap();

        assert_eq!(names(&group), ["Pictures 2", "Pictures"]);
    }

    #[test]
    fn should_reject_two_sources_with_the_same_name() {
        let result = SourceGroup::with_sources(
            SourceGroupId::from_uuid(Uuid::nil()),
            Name::new("Documents").unwrap(),
            vec![
                Source {
                    name: source_name("photos"),
                    folder: absolute_path("/home/anna/photos"),
                },
                Source {
                    name: source_name("Photos"),
                    folder: absolute_path("/mnt/old/photos"),
                },
            ],
        );

        assert_eq!(
            result,
            Err(SourceGroupError::DuplicateSourceName(source_name("Photos")))
        );
    }
}
