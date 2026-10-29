//! Copying a file so it only appears under its real name once it is complete.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use application::ports::file_system::{FileSystemError, FileSystemErrorKind};
use domain::snapshot::content_hash::ContentHash;
use filetime::FileTime;
use tokio::sync::mpsc::UnboundedSender;

use super::errors::IoErrorAt;

/// Size of the pieces a file is copied and its progress reported in.
const CHUNK_SIZE_IN_BYTES: usize = 1024 * 1024;
/// Suffix of a copy that isn't complete yet. A resumed run removes leftovers with it.
const INCOMPLETE_SUFFIX: &str = ".lazymum-incomplete";

/// Copies contents and last-modified time and returns the hash of what was copied.
///
/// Stops when nobody receives the progress anymore.
pub(super) fn copy_file(
    source: &Path,
    destination: &Path,
    progress: &UnboundedSender<u64>,
) -> Result<ContentHash, FileSystemError> {
    let mut input = File::open(source).map_err(|error| error.at(source))?;
    let source_metadata = input.metadata().map_err(|error| error.at(source))?;
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.at(parent))?;
    }
    let incomplete = incomplete_path(destination);
    let result = write_copy(&mut input, &incomplete, progress).and_then(|content_hash| {
        let modified = FileTime::from_last_modification_time(&source_metadata);
        filetime::set_file_mtime(&incomplete, modified).map_err(|error| error.at(&incomplete))?;
        Ok(content_hash)
    });
    let content_hash = result.inspect_err(|_| {
        // A failed copy must not leave anything behind. A leftover would be removed on resume anyway.
        let _ = std::fs::remove_file(&incomplete);
    })?;
    std::fs::rename(&incomplete, destination).map_err(|error| error.at(destination))?;
    Ok(content_hash)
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
) -> Result<ContentHash, FileSystemError> {
    let mut output = File::create(incomplete).map_err(|error| error.at(incomplete))?;
    let content_hash = read_chunks(input, incomplete, |chunk| {
        output
            .write_all(chunk)
            .map_err(|error| error.at(incomplete))?;
        // The run stopped and dropped the receiver, so the rest of the copy is wasted work.
        if progress.send(chunk.len() as u64).is_err() {
            return Err(FileSystemError {
                path: incomplete.to_path_buf(),
                kind: FileSystemErrorKind::Other("copy abandoned".to_string()),
            });
        }
        Ok(())
    })?;
    // The data must be on the drive before the copy gets its real name.
    output.sync_all().map_err(|error| error.at(incomplete))?;
    Ok(content_hash)
}

/// The hash of a file's contents, read the same way a copy reads them.
pub(super) fn hash_file(path: &Path) -> Result<ContentHash, FileSystemError> {
    let mut input = File::open(path).map_err(|error| error.at(path))?;
    read_chunks(&mut input, path, |_| Ok(()))
}

/// Reads the whole file in chunks, hands each to `each_chunk` and returns the hash of the contents.
fn read_chunks(
    input: &mut File,
    path: &Path,
    mut each_chunk: impl FnMut(&[u8]) -> Result<(), FileSystemError>,
) -> Result<ContentHash, FileSystemError> {
    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0; CHUNK_SIZE_IN_BYTES];
    loop {
        let read = fill(input, &mut buffer).map_err(|error| error.at(path))?;
        if read == 0 {
            return Ok(ContentHash::from_bytes(*hasher.finalize().as_bytes()));
        }
        hasher.update(&buffer[..read]);
        each_chunk(&buffer[..read])?;
    }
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
