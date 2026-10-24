//! Listing everything below a folder without following symbolic links.

use std::fs::{FileType, Metadata};
use std::path::Path;

use application::ports::file_system::{
    FileSystemError, FileSystemErrorKind, UnreadableEntry, WalkedTree,
};
use domain::relative_path::RelativePath;
use domain::snapshot::file_metadata::{FileKind, FileMetadata};
use jiff::Timestamp;
use walkdir::WalkDir;

use super::errors::IoErrorAt;

pub(super) fn walk(root: &Path) -> Result<WalkedTree, FileSystemError> {
    let root_metadata = std::fs::metadata(root).map_err(|error| error.at(root))?;
    if !root_metadata.is_dir() {
        return Err(FileSystemError {
            path: root.to_path_buf(),
            kind: FileSystemErrorKind::NotFound,
        });
    }
    let mut walked = WalkedTree::default();
    for entry in WalkDir::new(root).min_depth(1).follow_links(false) {
        match entry {
            Ok(entry) if entry.file_type().is_dir() => {}
            Ok(entry) => {
                let Some(relative_path) = relative_path(root, entry.path()) else {
                    continue;
                };
                match read_entry(entry.path(), entry.file_type(), relative_path.clone()) {
                    Ok(Some(file)) => walked.files.push(file),
                    // Sockets, pipes and devices are not files a user backs up.
                    Ok(None) => {}
                    Err(kind) => walked.unreadable_entries.push(UnreadableEntry {
                        relative_path,
                        kind,
                    }),
                }
            }
            Err(error) => {
                let Some(relative_path) = error.path().and_then(|path| relative_path(root, path))
                else {
                    continue;
                };
                let path = error.path().unwrap_or(root).to_path_buf();
                let kind = match error.into_io_error() {
                    Some(io_error) => io_error.at(&path).kind,
                    None => FileSystemErrorKind::Other("folder loop".to_string()),
                };
                walked.unreadable_entries.push(UnreadableEntry {
                    relative_path,
                    kind,
                });
            }
        }
    }
    walked
        .files
        .sort_by(|first, second| first.relative_path.cmp(&second.relative_path));
    walked
        .unreadable_entries
        .sort_by(|first, second| first.relative_path.cmp(&second.relative_path));
    Ok(walked)
}

/// The entry's path below the root, `/`-separated. Names that aren't valid Unicode are lossily converted.
fn relative_path(root: &Path, path: &Path) -> Option<RelativePath> {
    let relative = path.strip_prefix(root).ok()?;
    let components: Vec<String> = relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect();
    RelativePath::new(&components.join("/")).ok()
}

fn read_entry(
    path: &Path,
    file_type: FileType,
    relative_path: RelativePath,
) -> Result<Option<FileMetadata>, FileSystemErrorKind> {
    let kind = if file_type.is_file() {
        FileKind::RegularFile
    } else if file_type.is_symlink() {
        let target = std::fs::read_link(path).map_err(|error| error.at(path).kind)?;
        let target_path = target.to_str().ok_or_else(|| {
            FileSystemErrorKind::Other("link target is not valid Unicode".to_string())
        })?;
        FileKind::SymbolicLink {
            target_path: target_path.to_string(),
        }
    } else {
        return Ok(None);
    };
    let metadata = std::fs::symlink_metadata(path).map_err(|error| error.at(path).kind)?;
    if path.to_str().is_none() {
        return Err(FileSystemErrorKind::Other(
            "name is not valid Unicode".to_string(),
        ));
    }
    Ok(Some(FileMetadata {
        relative_path,
        kind,
        size_in_bytes: metadata.len(),
        last_modified_at: last_modified_at(&metadata, path)?,
    }))
}

fn last_modified_at(metadata: &Metadata, path: &Path) -> Result<Timestamp, FileSystemErrorKind> {
    let modified = metadata.modified().map_err(|error| error.at(path).kind)?;
    Timestamp::try_from(modified).map_err(|error| FileSystemErrorKind::Other(error.to_string()))
}
