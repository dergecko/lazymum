//! Manifests as JSON Lines: a header, one line per file, and a closing line once the snapshot is finished.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;

use application::ports::backup_metadata::{BackupMetadataError, RecordedManifest};
use application::ports::file_system::FileSystemError;
use domain::relative_path::RelativePath;
use domain::snapshot::content_hash::ContentHash;
use domain::snapshot::file_metadata::{FileKind, FileMetadata, Manifest};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::{header, parse_object, write_atomically};
use crate::file_system::create_parent;
use crate::file_system::errors::IoErrorAt;

const MANIFEST: &str = "lazymum-manifest";

/// One line of the manifest after the header.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Line {
    Entry(EntryLine),
    Complete { complete: bool },
}

#[derive(Serialize, Deserialize)]
struct EntryLine {
    path: String,
    #[serde(flatten)]
    kind: KindLine,
    size: u64,
    modified: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hash: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum KindLine {
    File,
    Link { target: String },
}

fn to_line(file: &FileMetadata, content_hash: Option<ContentHash>) -> Line {
    Line::Entry(EntryLine {
        path: file.relative_path.as_str().to_string(),
        kind: match &file.kind {
            FileKind::RegularFile => KindLine::File,
            FileKind::SymbolicLink { target_path } => KindLine::Link {
                target: target_path.clone(),
            },
        },
        size: file.size_in_bytes,
        modified: file.last_modified_at,
        hash: content_hash.map(|hash| hash.to_string()),
    })
}

fn from_line(line: EntryLine) -> Option<(FileMetadata, Option<ContentHash>)> {
    let content_hash = match line.hash {
        Some(hash) => Some(hash.parse().ok()?),
        None => None,
    };
    let file = FileMetadata {
        relative_path: RelativePath::new(&line.path).ok()?,
        kind: match line.kind {
            KindLine::File => FileKind::RegularFile,
            KindLine::Link { target } => FileKind::SymbolicLink {
                target_path: target,
            },
        },
        size_in_bytes: line.size,
        last_modified_at: line.modified,
    };
    Some((file, content_hash))
}

/// Reads a manifest. A damaged last line is an append that was cut off and is left out.
pub(super) fn read(path: &Path) -> Result<RecordedManifest, BackupMetadataError> {
    let file = File::open(path).map_err(|error| error.at(path))?;
    let mut lines = BufReader::new(file).lines().peekable();
    let first_line = lines.next().and_then(Result::ok).unwrap_or_default();
    parse_object(&first_line, MANIFEST)?;
    let mut recorded = RecordedManifest {
        manifest: Manifest::default(),
        is_complete: false,
    };
    while let Some(line) = lines.next() {
        let is_last = lines.peek().is_none();
        let entry = match line.ok().and_then(|line| serde_json::from_str(&line).ok()) {
            Some(Line::Complete { complete }) => {
                recorded.is_complete = complete;
                continue;
            }
            Some(Line::Entry(entry)) => from_line(entry),
            None => None,
        };
        match entry {
            Some(entry) => {
                recorded.manifest.extend([entry]);
                recorded.is_complete = false;
            }
            None if is_last => break,
            None => return Err(BackupMetadataError::NotLazymumFile),
        }
    }
    Ok(recorded)
}

fn write_lines(output: &mut impl Write, lines: impl Iterator<Item = Line>) -> std::io::Result<()> {
    for line in lines {
        serde_json::to_writer(&mut *output, &line)?;
        output.write_all(b"\n")?;
    }
    output.flush()
}

fn entry_lines(entries: &Manifest) -> impl Iterator<Item = Line> {
    entries.entries().map(|(file, hash)| to_line(file, hash))
}

/// Replaces the manifest with a header and `entries`.
pub(super) fn start(path: &Path, entries: &Manifest) -> Result<(), FileSystemError> {
    let mut contents = header_line().into_bytes();
    write_lines(&mut contents, entry_lines(entries)).map_err(|error| error.at(path))?;
    write_atomically(path, &contents)
}

/// Adds lines to the manifest, with a header first if it is new.
fn append(path: &Path, lines: impl Iterator<Item = Line>) -> Result<(), FileSystemError> {
    create_parent(path)?;
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|error| error.at(path))?;
    let is_new = file.metadata().map_err(|error| error.at(path))?.len() == 0;
    let mut output = BufWriter::new(file);
    let result = (|| {
        if is_new {
            output.write_all(header_line().as_bytes())?;
        }
        write_lines(&mut output, lines)
    })();
    result.map_err(|error| error.at(path))
}

fn header_line() -> String {
    format!("{}\n", header(MANIFEST))
}

/// Adds `entries` to the manifest.
pub(super) fn append_entries(path: &Path, entries: &Manifest) -> Result<(), FileSystemError> {
    append(path, entry_lines(entries))
}

/// Closes the manifest, so readers know it lists every file.
pub(super) fn finish(path: &Path) -> Result<(), FileSystemError> {
    append(path, std::iter::once(Line::Complete { complete: true }))
}
