//! The computer's own file system, including mounted drives and network shares.

mod capabilities;
pub(crate) mod copy;
pub(crate) mod errors;
mod walk;

use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};

use application::ports::file_system::{
    FileSystem, FileSystemError, FileSystemErrorKind, WalkedTree,
};
use domain::absolute_path::AbsolutePath;
use domain::snapshot::change_plan::DestinationCapabilities;
use tokio::sync::mpsc::UnboundedSender;

use errors::IoErrorAt;

/// [`FileSystem`] on the local disks. Every operation runs on Tokio's blocking threads.
#[derive(Debug, Clone, Copy, Default)]
pub struct LocalFileSystem;

/// Runs blocking file system work without stalling the async runtime.
pub(crate) async fn blocking<T: Send + 'static, E: From<FileSystemError> + Send + 'static>(
    work: impl FnOnce() -> Result<T, E> + Send + 'static,
) -> Result<T, E> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| {
            Err(FileSystemError {
                path: PathBuf::new(),
                kind: FileSystemErrorKind::Other(error.to_string()),
            }
            .into())
        })
}

pub(crate) fn create_parent(path: &Path) -> Result<(), FileSystemError> {
    match path.parent() {
        Some(parent) => std::fs::create_dir_all(parent).map_err(|error| error.at(parent)),
        None => Ok(()),
    }
}

/// Creates a symbolic link. Windows needs a permission or developer mode for it.
fn create_symbolic_link(target_path: &str, link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target_path, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target_path, link)
    }
}

impl FileSystem for LocalFileSystem {
    fn walk(
        &self,
        root: &AbsolutePath,
    ) -> impl Future<Output = Result<WalkedTree, FileSystemError>> + Send {
        let root = root.as_path().to_path_buf();
        blocking(move || walk::walk(&root))
    }

    fn copy_file(
        &self,
        source: &AbsolutePath,
        destination: &AbsolutePath,
        progress: UnboundedSender<u64>,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        let source = source.as_path().to_path_buf();
        let destination = destination.as_path().to_path_buf();
        blocking(move || copy::copy_file(&source, &destination, &progress))
    }

    fn hard_link(
        &self,
        existing_file: &AbsolutePath,
        link: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        let existing_file = existing_file.as_path().to_path_buf();
        let link = link.as_path().to_path_buf();
        blocking(move || {
            create_parent(&link)?;
            std::fs::hard_link(&existing_file, &link).map_err(|error| error.at(&link))
        })
    }

    fn create_symbolic_link(
        &self,
        target_path: &str,
        link: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        let target_path = target_path.to_string();
        let link = link.as_path().to_path_buf();
        blocking(move || {
            create_parent(&link)?;
            create_symbolic_link(&target_path, &link).map_err(|error| error.at(&link))
        })
    }

    fn rename(
        &self,
        from: &AbsolutePath,
        to: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        let from = from.as_path().to_path_buf();
        let to = to.as_path().to_path_buf();
        blocking(move || {
            // The operating systems would replace an existing file or empty folder silently.
            if std::fs::symlink_metadata(&to).is_ok() {
                return Err(FileSystemError {
                    path: to,
                    kind: FileSystemErrorKind::AlreadyExists,
                });
            }
            create_parent(&to)?;
            std::fs::rename(&from, &to).map_err(|error| error.at(&from))
        })
    }

    fn remove_file(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        let path = path.as_path().to_path_buf();
        blocking(move || std::fs::remove_file(&path).map_err(|error| error.at(&path)))
    }

    fn remove_directory_recursively(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        let path = path.as_path().to_path_buf();
        blocking(move || std::fs::remove_dir_all(&path).map_err(|error| error.at(&path)))
    }

    fn create_directory_all(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        let path = path.as_path().to_path_buf();
        blocking(move || std::fs::create_dir_all(&path).map_err(|error| error.at(&path)))
    }

    fn read_text_file(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<String, FileSystemError>> + Send {
        let path = path.as_path().to_path_buf();
        blocking(move || std::fs::read_to_string(&path).map_err(|error| error.at(&path)))
    }

    fn write_text_file(
        &self,
        path: &AbsolutePath,
        contents: &str,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        let path = path.as_path().to_path_buf();
        let contents = contents.to_string();
        blocking(move || {
            create_parent(&path)?;
            std::fs::write(&path, contents).map_err(|error| error.at(&path))
        })
    }

    fn list_directory_names(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<Vec<String>, FileSystemError>> + Send {
        let path = path.as_path().to_path_buf();
        blocking(move || {
            let mut names = Vec::new();
            for entry in std::fs::read_dir(&path).map_err(|error| error.at(&path))? {
                let entry = entry.map_err(|error| error.at(&path))?;
                names.push(entry.file_name().to_string_lossy().into_owned());
            }
            names.sort();
            Ok(names)
        })
    }

    fn destination_capabilities(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<DestinationCapabilities, FileSystemError>> + Send {
        let path = path.as_path().to_path_buf();
        blocking(move || capabilities::destination_capabilities(&path))
    }

    fn free_space_in_bytes(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<u64, FileSystemError>> + Send {
        let path = path.as_path().to_path_buf();
        blocking(move || capabilities::free_space_in_bytes(&path))
    }
}

#[cfg(test)]
mod tests;
