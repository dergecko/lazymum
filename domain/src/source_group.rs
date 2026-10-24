//! A named list of folders that are backed up together.

use crate::absolute_path::AbsolutePath;
use crate::ids::SourceGroupId;
use crate::name::Name;

/// Folders backed up together, e.g. "Documents and Photos".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceGroup {
    id: SourceGroupId,
    name: Name,
    source_folders: Vec<AbsolutePath>,
}

/// Reasons the source folders of a [`SourceGroup`] are invalid.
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
}

impl SourceGroup {
    /// Creates a group after validating its folders.
    pub fn new(
        id: SourceGroupId,
        name: Name,
        source_folders: Vec<AbsolutePath>,
    ) -> Result<Self, SourceGroupError> {
        validate_source_folders(&source_folders)?;
        Ok(Self {
            id,
            name,
            source_folders,
        })
    }

    /// The group's id.
    pub fn id(&self) -> SourceGroupId {
        self.id
    }

    /// The group's name.
    pub fn name(&self) -> &Name {
        &self.name
    }

    /// The folders in the order the user added them.
    pub fn source_folders(&self) -> &[AbsolutePath] {
        &self.source_folders
    }

    /// Changes the name.
    pub fn rename(&mut self, name: Name) {
        self.name = name;
    }

    /// Replaces all folders, leaving the group unchanged when the new folders are invalid.
    pub fn replace_source_folders(
        &mut self,
        source_folders: Vec<AbsolutePath>,
    ) -> Result<(), SourceGroupError> {
        validate_source_folders(&source_folders)?;
        self.source_folders = source_folders;
        Ok(())
    }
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
    use crate::absolute_path::absolute_path;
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
}
