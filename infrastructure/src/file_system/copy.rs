//! Copying a file so it only appears under its real name once it is complete.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use application::ports::file_system::{FileSystemError, FileSystemErrorKind};
use filetime::FileTime;
use tokio::sync::mpsc::UnboundedSender;

use super::errors::IoErrorAt;

/// Size of the pieces a file is copied and its progress reported in.
const CHUNK_SIZE_IN_BYTES: usize = 1024 * 1024;
/// Suffix of a copy that isn't complete yet. A resumed run removes leftovers with it.
const INCOMPLETE_SUFFIX: &str = ".lazymum-incomplete";

/// Copies contents and last-modified time. Stops when nobody receives the progress anymore.
pub(super) fn copy_file(
    source: &Path,
    destination: &Path,
    progress: &UnboundedSender<u64>,
) -> Result<(), FileSystemError> {
    let mut input = File::open(source).map_err(|error| error.at(source))?;
    let source_metadata = input.metadata().map_err(|error| error.at(source))?;
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.at(parent))?;
    }
    let incomplete = incomplete_path(destination);
    let result = write_copy(&mut input, &incomplete, progress).and_then(|()| {
        let modified = FileTime::from_last_modification_time(&source_metadata);
        filetime::set_file_mtime(&incomplete, modified).map_err(|error| error.at(&incomplete))
    });
    if let Err(error) = result {
        // A failed copy must not leave anything behind. A leftover would be removed on resume anyway.
        let _ = std::fs::remove_file(&incomplete);
        return Err(error);
    }
    std::fs::rename(&incomplete, destination).map_err(|error| error.at(destination))
}

/// Where a file is written until it is complete.
pub(crate) fn incomplete_path(destination: &Path) -> PathBuf {
    let mut name = destination.file_name().unwrap_or_default().to_os_string();
    name.push(INCOMPLETE_SUFFIX);
    destination.with_file_name(name)
}

fn write_copy(
    input: &mut File,
    incomplete: &Path,
    progress: &UnboundedSender<u64>,
) -> Result<(), FileSystemError> {
    let mut output = File::create(incomplete).map_err(|error| error.at(incomplete))?;
    let mut buffer = vec![0; CHUNK_SIZE_IN_BYTES];
    loop {
        let read = fill(input, &mut buffer).map_err(|error| error.at(incomplete))?;
        if read == 0 {
            break;
        }
        output
            .write_all(&buffer[..read])
            .map_err(|error| error.at(incomplete))?;
        // The run stopped and dropped the receiver, so the rest of the copy is wasted work.
        if progress.send(read as u64).is_err() {
            return Err(FileSystemError {
                path: incomplete.to_path_buf(),
                kind: FileSystemErrorKind::Other("copy abandoned".to_string()),
            });
        }
    }
    // The data must be on the drive before the copy gets its real name.
    output.sync_all().map_err(|error| error.at(incomplete))
}

/// Reads until the buffer is full or the file ends, so progress comes in whole chunks.
fn fill(input: &mut File, buffer: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match input.read(&mut buffer[filled..]) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(filled)
}
