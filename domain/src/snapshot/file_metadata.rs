//! What is known about a file without reading its contents.

use std::collections::BTreeMap;

use jiff::{SignedDuration, Timestamp};

use crate::absolute_path::AbsolutePath;
use crate::relative_path::RelativePath;
use crate::snapshot::content_hash::ContentHash;
use crate::snapshot::single_folder;
use crate::snapshot::snapshot_info::SNAPSHOT_INFO_FILE_NAME;

/// Name of the manifest file at the top of every snapshot.
pub const MANIFEST_FILE_NAME: &str = ".lazymum-manifest";

/// Modification times closer than this count as equal, because FAT stores them in 2 second steps.
const LAST_MODIFIED_TOLERANCE: SignedDuration = SignedDuration::from_secs(2);

/// Kind of file system entry that is backed up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileKind {
    /// A file with contents.
    RegularFile,
    /// A symbolic link, copied as a link and never followed.
    SymbolicLink {
        /// Where the link points, exactly as stored in the link.
        target_path: String,
    },
}

/// Size, kind and modification time of one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMetadata {
    /// Location inside the source folder or snapshot.
    pub relative_path: RelativePath,
    /// Regular file or symbolic link.
    pub kind: FileKind,
    /// Size of the contents.
    pub size_in_bytes: u64,
    /// When the contents last changed.
    pub last_modified_at: Timestamp,
}

impl FileMetadata {
    /// Whether this file matches its earlier version by kind, size and modification time.
    pub fn is_unchanged_since(&self, earlier_version: &FileMetadata) -> bool {
        let modification_time_difference = self
            .last_modified_at
            .duration_since(earlier_version.last_modified_at)
            .abs();
        self.kind == earlier_version.kind
            && self.size_in_bytes == earlier_version.size_in_bytes
            && modification_time_difference <= LAST_MODIFIED_TOLERANCE
    }

    /// Whether this entry holds what `other` holds.
    ///
    /// A link counts by its target only, because creating it gives it the current time.
    pub fn matches(&self, other: &FileMetadata) -> bool {
        match self.kind {
            FileKind::RegularFile => self.is_unchanged_since(other),
            FileKind::SymbolicLink { .. } => self.kind == other.kind,
        }
    }
}

/// Files of one snapshot, looked up by relative path, with the content hashes known for them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Manifest {
    files: BTreeMap<RelativePath, FileMetadata>,
    content_hashes: BTreeMap<RelativePath, ContentHash>,
}

impl Manifest {
    /// Creates a manifest. A later entry for the same path replaces an earlier one.
    pub fn new(files: impl IntoIterator<Item = FileMetadata>) -> Self {
        let files = files
            .into_iter()
            .map(|file| (file.relative_path.clone(), file))
            .collect();
        Self {
            files,
            content_hashes: BTreeMap::new(),
        }
    }

    /// The same files with known content hashes. Hashes of paths the manifest doesn't hold are left out.
    pub fn with_content_hashes(
        mut self,
        content_hashes: impl IntoIterator<Item = (RelativePath, ContentHash)>,
    ) -> Self {
        let known = content_hashes
            .into_iter()
            .filter(|(path, _)| self.files.contains_key(path));
        self.content_hashes.extend(known);
        self
    }

    /// The file at `relative_path`, if the snapshot contains it.
    pub fn get(&self, relative_path: &RelativePath) -> Option<&FileMetadata> {
        self.files.get(relative_path)
    }

    /// Each file with its content hash, if known, sorted by path.
    pub fn entries(&self) -> impl Iterator<Item = (&FileMetadata, Option<ContentHash>)> {
        self.files()
            .map(|file| (file, self.content_hash(&file.relative_path)))
    }

    /// The content hash of the file at `relative_path`, if it is known.
    pub fn content_hash(&self, relative_path: &RelativePath) -> Option<ContentHash> {
        self.content_hashes.get(relative_path).copied()
    }

    /// All files in the snapshot, sorted by path.
    pub fn files(&self) -> impl Iterator<Item = &FileMetadata> {
        self.files.values()
    }

    /// The files below `prefix`, e.g. one source of a snapshot, with paths relative to it.
    pub fn below(&self, prefix: &RelativePath) -> Manifest {
        let strip = |path: &RelativePath| path.strip_prefix(prefix);
        let files = self.files().filter_map(|file| {
            Some(FileMetadata {
                relative_path: strip(&file.relative_path)?,
                ..file.clone()
            })
        });
        let content_hashes = self
            .content_hashes
            .iter()
            .filter_map(|(path, hash)| Some((strip(path)?, *hash)));
        Manifest::new(files).with_content_hashes(content_hashes)
    }

    /// All paths in the snapshot, sorted.
    pub fn relative_paths(&self) -> impl Iterator<Item = &RelativePath> {
        self.files.keys()
    }
}

impl Extend<(FileMetadata, Option<ContentHash>)> for Manifest {
    /// Adds entries. A later entry for the same path replaces the file and its hash.
    fn extend<T: IntoIterator<Item = (FileMetadata, Option<ContentHash>)>>(&mut self, entries: T) {
        for (file, content_hash) in entries {
            match content_hash {
                Some(content_hash) => self
                    .content_hashes
                    .insert(file.relative_path.clone(), content_hash),
                None => self.content_hashes.remove(&file.relative_path),
            };
            self.files.insert(file.relative_path.clone(), file);
        }
    }
}

/// The manifest inside a snapshot folder.
pub fn manifest_file(snapshot_folder: &AbsolutePath) -> AbsolutePath {
    snapshot_folder.join(&single_folder(MANIFEST_FILE_NAME))
}

/// Whether `relative_path` inside a snapshot is a file lazymum keeps there rather than a backed up file.
pub fn is_lazymum_file(relative_path: &RelativePath) -> bool {
    [MANIFEST_FILE_NAME, SNAPSHOT_INFO_FILE_NAME].contains(&relative_path.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TEN_O_CLOCK, regular_file, relative_path, symbolic_link};
    use test_case::test_case;

    fn notes(size_in_bytes: u64, last_modified_at: &str) -> FileMetadata {
        regular_file("notes.txt", size_in_bytes, last_modified_at)
    }

    fn notes_link(target_path: &str) -> FileMetadata {
        symbolic_link("notes.txt", target_path, TEN_O_CLOCK)
    }

    #[test_case(notes(100, "2026-03-28T10:00:00Z") ; "identical")]
    #[test_case(notes(100, "2026-03-28T10:00:02Z") ; "modified two seconds later")]
    #[test_case(notes(100, "2026-03-28T09:59:58Z") ; "modified two seconds earlier")]
    fn should_treat_file_as_unchanged(current: FileMetadata) {
        let earlier_version = notes(100, "2026-03-28T10:00:00Z");

        assert!(current.is_unchanged_since(&earlier_version));
    }

    #[test_case(notes(101, "2026-03-28T10:00:00Z") ; "different size")]
    #[test_case(notes(100, "2026-03-28T10:00:03Z") ; "modified three seconds later")]
    #[test_case(notes_link("notes-backup.txt") ; "replaced by a symbolic link")]
    fn should_treat_file_as_changed(current: FileMetadata) {
        let earlier_version = notes(100, "2026-03-28T10:00:00Z");

        assert!(!current.is_unchanged_since(&earlier_version));
    }

    #[test]
    fn should_treat_symbolic_link_with_new_target_as_changed() {
        assert!(!notes_link("new.txt").is_unchanged_since(&notes_link("old.txt")));
    }

    fn hash(byte: u8) -> ContentHash {
        ContentHash::from_bytes([byte; 32])
    }

    #[test]
    fn should_keep_content_hashes_only_of_files_it_holds() {
        let manifest = Manifest::new([notes(100, "2026-03-28T10:00:00Z")]).with_content_hashes([
            (relative_path("notes.txt"), hash(1)),
            (relative_path("other.txt"), hash(2)),
        ]);

        assert_eq!(
            manifest.content_hash(&relative_path("notes.txt")),
            Some(hash(1))
        );
        assert_eq!(manifest.content_hash(&relative_path("other.txt")), None);
    }

    #[test]
    fn should_let_a_later_entry_replace_the_file_and_its_hash() {
        let mut manifest = Manifest::new([notes(100, "2026-03-28T10:00:00Z")])
            .with_content_hashes([(relative_path("notes.txt"), hash(1))]);

        manifest.extend([(notes(200, "2026-03-28T11:00:00Z"), None)]);

        assert_eq!(
            manifest.entries().collect::<Vec<_>>(),
            [(&notes(200, "2026-03-28T11:00:00Z"), None)]
        );
    }

    #[test_case(".lazymum-manifest", true ; "the manifest")]
    #[test_case(".lazymum-snapshot", true ; "the snapshot info")]
    #[test_case("photos/.lazymum-manifest", false ; "a backed up file of that name")]
    fn should_tell_files_lazymum_keeps_in_a_snapshot(path: &str, expected: bool) {
        assert_eq!(is_lazymum_file(&relative_path(path)), expected);
    }

    #[test]
    fn should_take_the_files_below_a_folder_with_their_hashes() {
        let manifest = Manifest::new([
            regular_file("photos/beach.jpg", 9, TEN_O_CLOCK),
            regular_file("photos/2026/dog.jpg", 7, TEN_O_CLOCK),
            regular_file("music/song.mp3", 5, TEN_O_CLOCK),
        ])
        .with_content_hashes([(relative_path("photos/beach.jpg"), hash(1))]);

        let photos = manifest.below(&relative_path("photos"));

        assert_eq!(
            photos,
            Manifest::new([
                regular_file("2026/dog.jpg", 7, TEN_O_CLOCK),
                regular_file("beach.jpg", 9, TEN_O_CLOCK),
            ])
            .with_content_hashes([(relative_path("beach.jpg"), hash(1))])
        );
    }

    #[test]
    fn should_find_file_in_manifest_by_relative_path() {
        let file = notes(100, "2026-03-28T10:00:00Z");
        let manifest = Manifest::new([file.clone()]);

        assert_eq!(manifest.get(&file.relative_path), Some(&file));
        assert_eq!(manifest.get(&relative_path("other.txt")), None);
    }
}
