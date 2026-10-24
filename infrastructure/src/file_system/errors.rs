//! Operating system errors as the port reports them.

use std::io;
use std::path::Path;

use application::ports::file_system::{FileSystemError, FileSystemErrorKind};

/// Attaches the path an operating system error happened on.
pub(super) trait IoErrorAt {
    fn at(self, path: &Path) -> FileSystemError;
}

impl IoErrorAt for io::Error {
    fn at(self, path: &Path) -> FileSystemError {
        let kind = match self.kind() {
            io::ErrorKind::NotFound => FileSystemErrorKind::NotFound,
            io::ErrorKind::PermissionDenied => FileSystemErrorKind::PermissionDenied,
            io::ErrorKind::AlreadyExists => FileSystemErrorKind::AlreadyExists,
            io::ErrorKind::StorageFull => FileSystemErrorKind::NoSpaceLeft,
            _ => FileSystemErrorKind::Other(self.to_string()),
        };
        FileSystemError {
            path: path.to_path_buf(),
            kind,
        }
    }
}
