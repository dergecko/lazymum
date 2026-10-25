//! Reading source folders and writing snapshots.

use std::future::Future;
use std::path::PathBuf;

use domain::absolute_path::AbsolutePath;
use domain::relative_path::RelativePath;
use domain::run::execution_record::{FailureReason, FileProblem};
use domain::snapshot::change_plan::DestinationCapabilities;
use domain::snapshot::file_metadata::FileMetadata;
use tokio::sync::mpsc::UnboundedSender;

/// What went wrong in a file system operation.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FileSystemErrorKind {
    /// The path doesn't exist.
    #[error("not found")]
    NotFound,
    /// The operating system refused access, e.g. because the file is locked.
    #[error("permission denied")]
    PermissionDenied,
    /// The destination is full.
    #[error("no space left")]
    NoSpaceLeft,
    /// Something already exists at the path.
    #[error("already exists")]
    AlreadyExists,
    /// Any other failure, with the operating system's message.
    #[error("{0}")]
    Other(String),
}

/// A failed file system operation and the path it concerned.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{kind} at `{}`", path.display())]
pub struct FileSystemError {
    /// The path the operation failed on.
    pub path: PathBuf,
    /// What went wrong.
    pub kind: FileSystemErrorKind,
}

/// An entry found while walking that could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadableEntry {
    /// The entry inside the walked folder.
    pub relative_path: RelativePath,
    /// Why it could not be read.
    pub kind: FileSystemErrorKind,
}

/// Everything found below a folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WalkedTree {
    /// Regular files and symbolic links, sorted by relative path.
    pub files: Vec<FileMetadata>,
    /// Entries that could not be read, sorted by relative path.
    pub unreadable_entries: Vec<UnreadableEntry>,
}

impl From<FileSystemErrorKind> for FileProblem {
    fn from(kind: FileSystemErrorKind) -> Self {
        match kind {
            FileSystemErrorKind::NotFound => Self::NotFound,
            FileSystemErrorKind::PermissionDenied => Self::PermissionDenied,
            FileSystemErrorKind::NoSpaceLeft => Self::NoSpaceLeft,
            FileSystemErrorKind::AlreadyExists => Self::AlreadyExists,
            FileSystemErrorKind::Other(message) => Self::Other(message),
        }
    }
}

impl From<FileSystemError> for FailureReason {
    fn from(error: FileSystemError) -> Self {
        Self::FileSystem {
            path: error.path,
            problem: error.kind.into(),
        }
    }
}

/// File system operations a backup run needs.
pub trait FileSystem: Send + Sync {
    /// Lists all files and symbolic links below `root` without following links.
    fn walk(
        &self,
        root: &AbsolutePath,
    ) -> impl Future<Output = Result<WalkedTree, FileSystemError>> + Send;

    /// Copies contents and last-modified time, creating missing folders and replacing an existing file.
    ///
    /// The copy appears under `destination` only when complete. Copied byte counts are sent on `progress`.
    fn copy_file(
        &self,
        source: &AbsolutePath,
        destination: &AbsolutePath,
        progress: UnboundedSender<u64>,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send;

    /// Creates a hard link to an existing file, creating missing folders.
    fn hard_link(
        &self,
        existing_file: &AbsolutePath,
        link: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send;

    /// Creates a symbolic link pointing to `target_path`, creating missing folders.
    fn create_symbolic_link(
        &self,
        target_path: &str,
        link: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send;

    /// Moves a file or folder. Fails when `to` already exists.
    fn rename(
        &self,
        from: &AbsolutePath,
        to: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send;

    /// Deletes a file or symbolic link.
    fn remove_file(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send;

    /// Deletes a folder and everything in it.
    fn remove_directory_recursively(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send;

    /// Creates a folder and any missing parents.
    fn create_directory_all(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send;

    /// Reads a small text file whole, such as a marker file.
    fn read_text_file(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<String, FileSystemError>> + Send;

    /// Writes a small text file, creating missing folders and replacing an existing file.
    fn write_text_file(
        &self,
        path: &AbsolutePath,
        contents: &str,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send;

    /// Names of the entries directly inside a folder, sorted.
    fn list_directory_names(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<Vec<String>, FileSystemError>> + Send;

    /// What the file system holding `path` can store.
    fn destination_capabilities(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<DestinationCapabilities, FileSystemError>> + Send;

    /// Free space on the file system holding `path`.
    fn free_space_in_bytes(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<u64, FileSystemError>> + Send;
}
