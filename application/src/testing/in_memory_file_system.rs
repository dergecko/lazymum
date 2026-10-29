//! A file system kept in memory, with hard links, free space and locked files.

mod records;

use std::collections::{BTreeMap, HashSet};
use std::future::{Future, ready};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use domain::absolute_path::AbsolutePath;
use domain::relative_path::RelativePath;
use domain::snapshot::change_plan::DestinationCapabilities;
use domain::snapshot::file_metadata::{FileKind, FileMetadata};
use jiff::Timestamp;
use tokio::sync::mpsc::UnboundedSender;

use crate::ports::file_system::{
    FileSystem, FileSystemError, FileSystemErrorKind, UnreadableEntry, WalkedTree,
};

/// Free space until a test sets it.
const DEFAULT_FREE_SPACE_IN_BYTES: u64 = 1024 * 1024 * 1024 * 1024;
/// Size of the progress steps reported while copying.
const COPY_CHUNK_SIZE_IN_BYTES: usize = 4096;

/// A [`FileSystem`] in memory, for tests.
#[derive(Debug)]
pub struct InMemoryFileSystem {
    state: Mutex<State>,
    before_copy: Mutex<Option<BeforeCopyHook>>,
}

/// Code a test runs before each copy, e.g. to stop a run at a precise moment.
struct BeforeCopyHook(Box<dyn Fn(&AbsolutePath) + Send + Sync>);

impl std::fmt::Debug for BeforeCopyHook {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("BeforeCopyHook")
    }
}

#[derive(Debug)]
struct State {
    entries: BTreeMap<PathBuf, Entry>,
    unreadable_paths: HashSet<PathBuf>,
    free_space_in_bytes: u64,
    capabilities_by_mount_path: Vec<(AbsolutePath, DestinationCapabilities)>,
    /// The entries of each unplugged drive, by mount path, kept for plugging it in again.
    unplugged_drives: BTreeMap<PathBuf, Vec<(PathBuf, Entry)>>,
}

#[derive(Debug)]
enum Entry {
    Directory,
    /// Hard links to the same file share one `StoredFile`.
    File(Arc<StoredFile>),
    SymbolicLink {
        target_path: String,
        last_modified_at: Timestamp,
    },
}

#[derive(Debug)]
struct StoredFile {
    contents: Vec<u8>,
    last_modified_at: Timestamp,
    /// What lazymum wrote into the file, kept as a value instead of text.
    record: Option<records::Record>,
}

impl Default for InMemoryFileSystem {
    fn default() -> Self {
        Self {
            state: Mutex::new(State {
                entries: BTreeMap::new(),
                unreadable_paths: HashSet::new(),
                free_space_in_bytes: DEFAULT_FREE_SPACE_IN_BYTES,
                capabilities_by_mount_path: Vec::new(),
                unplugged_drives: BTreeMap::new(),
            }),
            before_copy: Mutex::new(None),
        }
    }
}

impl InMemoryFileSystem {
    /// Capabilities of drives without [`InMemoryFileSystem::set_capabilities`].
    pub const FULL_FEATURED: DestinationCapabilities = DestinationCapabilities {
        supports_hard_links: true,
        supports_symbolic_links: true,
        maximum_file_size_in_bytes: None,
    };

    /// Creates a folder and any missing parents.
    pub fn add_directory(&self, path: &AbsolutePath) {
        let mut state = self.state();
        state.create_parents(path.as_path());
        state
            .entries
            .entry(path.as_path().to_path_buf())
            .or_insert(Entry::Directory);
    }

    /// Creates a file, creating missing folders.
    pub fn add_file(&self, path: &AbsolutePath, contents: &[u8], last_modified_at: Timestamp) {
        let mut state = self.state();
        state.create_parents(path.as_path());
        let file = StoredFile {
            contents: contents.to_vec(),
            last_modified_at,
            record: None,
        };
        state
            .entries
            .insert(path.as_path().to_path_buf(), Entry::File(Arc::new(file)));
    }

    /// Creates a symbolic link, creating missing folders.
    pub fn add_symbolic_link(
        &self,
        path: &AbsolutePath,
        target_path: &str,
        last_modified_at: Timestamp,
    ) {
        let mut state = self.state();
        state.create_parents(path.as_path());
        state.entries.insert(
            path.as_path().to_path_buf(),
            Entry::SymbolicLink {
                target_path: target_path.to_string(),
                last_modified_at,
            },
        );
    }

    /// The contents of a file, or `None` if there is no file at the path.
    pub fn file_contents(&self, path: &AbsolutePath) -> Option<Vec<u8>> {
        match self.state().entries.get(path.as_path()) {
            Some(Entry::File(file)) => Some(file.contents.clone()),
            _ => None,
        }
    }

    /// Whether both paths are hard links to the same file.
    pub fn are_hard_linked(&self, first: &AbsolutePath, second: &AbsolutePath) -> bool {
        let state = self.state();
        match (
            state.entries.get(first.as_path()),
            state.entries.get(second.as_path()),
        ) {
            (Some(Entry::File(first)), Some(Entry::File(second))) => Arc::ptr_eq(first, second),
            _ => false,
        }
    }

    /// Makes walking report the file as unreadable and copying or reading it fail, like a locked file.
    pub fn make_unreadable(&self, path: &AbsolutePath) {
        self.state()
            .unreadable_paths
            .insert(path.as_path().to_path_buf());
    }

    /// Makes a file readable again, like a drive that finished mounting.
    pub fn make_readable(&self, path: &AbsolutePath) {
        self.state().unreadable_paths.remove(path.as_path());
    }

    /// Sets the free space shared by all drives.
    pub fn set_free_space_in_bytes(&self, free_space_in_bytes: u64) {
        self.state().free_space_in_bytes = free_space_in_bytes;
    }

    /// Sets the capabilities of the drive mounted at `mount_path`.
    pub fn set_capabilities(
        &self,
        mount_path: &AbsolutePath,
        capabilities: DestinationCapabilities,
    ) {
        self.state()
            .capabilities_by_mount_path
            .push((mount_path.clone(), capabilities));
    }

    /// Unplugs the drive at `mount_path`: everything below it is gone and every operation there fails.
    pub fn unplug(&self, mount_path: &AbsolutePath) {
        let mut state = self.state();
        let removed = state
            .descendants_and_self(mount_path.as_path())
            .into_iter()
            .filter_map(|path| state.entries.remove(&path).map(|entry| (path, entry)))
            .collect();
        state
            .unplugged_drives
            .insert(mount_path.as_path().to_path_buf(), removed);
    }

    /// Plugs an unplugged drive in again, with everything it held.
    pub fn plug_in(&self, mount_path: &AbsolutePath) {
        let mut state = self.state();
        if let Some(entries) = state.unplugged_drives.remove(mount_path.as_path()) {
            state.entries.extend(entries);
        }
    }

    /// Runs `hook` with the source path before every copy.
    pub fn run_before_copy(&self, hook: impl Fn(&AbsolutePath) + Send + Sync + 'static) {
        *self.before_copy.lock().unwrap() = Some(BeforeCopyHook(Box::new(hook)));
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    /// Runs `operation` unless one of `paths` is on an unplugged drive, which fails like a missing path.
    fn on_plugged_in_drives<T>(
        &self,
        paths: &[&AbsolutePath],
        operation: impl FnOnce(&mut State) -> Result<T, FileSystemError>,
    ) -> Result<T, FileSystemError> {
        let mut state = self.state();
        let unplugged = paths.iter().find(|path| {
            state
                .unplugged_drives
                .keys()
                .any(|mount_path| path.as_path().starts_with(mount_path))
        });
        match unplugged {
            Some(path) => Err(error(path.as_path(), FileSystemErrorKind::NotFound)),
            None => operation(&mut state),
        }
    }
}

impl State {
    fn create_parents(&mut self, path: &Path) {
        for ancestor in path.ancestors().skip(1) {
            self.entries
                .entry(ancestor.to_path_buf())
                .or_insert(Entry::Directory);
        }
    }

    fn descendants_and_self(&self, path: &Path) -> Vec<PathBuf> {
        self.entries
            .keys()
            .filter(|key| key.starts_with(path))
            .cloned()
            .collect()
    }

    fn remove_entry(&mut self, path: &Path) {
        if let Some(Entry::File(file)) = self.entries.remove(path) {
            // The last link going away frees the space, as on a real drive.
            if Arc::strong_count(&file) == 1 {
                self.free_space_in_bytes = self
                    .free_space_in_bytes
                    .saturating_add(file.contents.len() as u64);
            }
        }
    }

    fn walk(&self, root: &AbsolutePath) -> Result<WalkedTree, FileSystemError> {
        if !matches!(self.entries.get(root.as_path()), Some(Entry::Directory)) {
            return Err(error(root.as_path(), FileSystemErrorKind::NotFound));
        }
        let mut walked = WalkedTree::default();
        for (path, entry) in &self.entries {
            let Ok(relative) = path.strip_prefix(root.as_path()) else {
                continue;
            };
            let Some(relative_path) = to_relative_path(relative) else {
                continue;
            };
            if self.unreadable_paths.contains(path) {
                walked.unreadable_entries.push(UnreadableEntry {
                    relative_path,
                    kind: FileSystemErrorKind::PermissionDenied,
                });
                continue;
            }
            match entry {
                Entry::Directory => {}
                Entry::File(file) => walked.files.push(FileMetadata {
                    relative_path,
                    kind: FileKind::RegularFile,
                    size_in_bytes: file.contents.len() as u64,
                    last_modified_at: file.last_modified_at,
                }),
                Entry::SymbolicLink {
                    target_path,
                    last_modified_at,
                } => walked.files.push(FileMetadata {
                    relative_path,
                    kind: FileKind::SymbolicLink {
                        target_path: target_path.clone(),
                    },
                    // Operating systems report the target's length as a link's size.
                    size_in_bytes: target_path.len() as u64,
                    last_modified_at: *last_modified_at,
                }),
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

    fn copy_file(
        &mut self,
        source: &AbsolutePath,
        destination: &AbsolutePath,
        progress: &UnboundedSender<u64>,
    ) -> Result<(), FileSystemError> {
        let Some(Entry::File(source_file)) = self.entries.get(source.as_path()) else {
            return Err(error(source.as_path(), FileSystemErrorKind::NotFound));
        };
        if self.unreadable_paths.contains(source.as_path()) {
            return Err(error(
                source.as_path(),
                FileSystemErrorKind::PermissionDenied,
            ));
        }
        let size_in_bytes = source_file.contents.len() as u64;
        if size_in_bytes > self.free_space_in_bytes {
            return Err(error(
                destination.as_path(),
                FileSystemErrorKind::NoSpaceLeft,
            ));
        }
        let copy = Arc::new(StoredFile {
            contents: source_file.contents.clone(),
            last_modified_at: source_file.last_modified_at,
            record: source_file.record.clone(),
        });
        self.remove_entry(destination.as_path());
        self.free_space_in_bytes -= size_in_bytes;
        self.create_parents(destination.as_path());
        for chunk in copy.contents.chunks(COPY_CHUNK_SIZE_IN_BYTES) {
            // A dropped receiver only means nobody watches the progress.
            let _ = progress.send(chunk.len() as u64);
        }
        self.entries
            .insert(destination.as_path().to_path_buf(), Entry::File(copy));
        Ok(())
    }

    fn hard_link(
        &mut self,
        existing_file: &AbsolutePath,
        link: &AbsolutePath,
    ) -> Result<(), FileSystemError> {
        let Some(Entry::File(file)) = self.entries.get(existing_file.as_path()) else {
            return Err(error(
                existing_file.as_path(),
                FileSystemErrorKind::NotFound,
            ));
        };
        let file = Arc::clone(file);
        self.insert_new(link, Entry::File(file))
    }

    fn insert_new(&mut self, path: &AbsolutePath, entry: Entry) -> Result<(), FileSystemError> {
        if self.entries.contains_key(path.as_path()) {
            return Err(error(path.as_path(), FileSystemErrorKind::AlreadyExists));
        }
        self.create_parents(path.as_path());
        self.entries.insert(path.as_path().to_path_buf(), entry);
        Ok(())
    }

    fn rename(&mut self, from: &AbsolutePath, to: &AbsolutePath) -> Result<(), FileSystemError> {
        if !self.entries.contains_key(from.as_path()) {
            return Err(error(from.as_path(), FileSystemErrorKind::NotFound));
        }
        if self.entries.contains_key(to.as_path()) {
            return Err(error(to.as_path(), FileSystemErrorKind::AlreadyExists));
        }
        self.create_parents(to.as_path());
        for old_path in self.descendants_and_self(from.as_path()) {
            if let Some(entry) = self.entries.remove(&old_path) {
                let below = old_path
                    .strip_prefix(from.as_path())
                    .unwrap_or(Path::new(""));
                let new_path = if below.as_os_str().is_empty() {
                    to.as_path().to_path_buf()
                } else {
                    to.as_path().join(below)
                };
                self.entries.insert(new_path, entry);
            }
        }
        Ok(())
    }

    fn remove_file(&mut self, path: &AbsolutePath) -> Result<(), FileSystemError> {
        match self.entries.get(path.as_path()) {
            Some(Entry::File(_) | Entry::SymbolicLink { .. }) => {
                self.remove_entry(path.as_path());
                Ok(())
            }
            Some(Entry::Directory) => Err(error(
                path.as_path(),
                FileSystemErrorKind::Other("is a directory".to_string()),
            )),
            None => Err(error(path.as_path(), FileSystemErrorKind::NotFound)),
        }
    }

    fn remove_directory_recursively(&mut self, path: &AbsolutePath) -> Result<(), FileSystemError> {
        if !matches!(self.entries.get(path.as_path()), Some(Entry::Directory)) {
            return Err(error(path.as_path(), FileSystemErrorKind::NotFound));
        }
        for removed_path in self.descendants_and_self(path.as_path()) {
            self.remove_entry(&removed_path);
        }
        Ok(())
    }

    fn create_directory_all(&mut self, path: &AbsolutePath) -> Result<(), FileSystemError> {
        match self.entries.get(path.as_path()) {
            Some(Entry::Directory) => Ok(()),
            Some(_) => Err(error(path.as_path(), FileSystemErrorKind::AlreadyExists)),
            None => {
                self.create_parents(path.as_path());
                self.entries
                    .insert(path.as_path().to_path_buf(), Entry::Directory);
                Ok(())
            }
        }
    }

    fn read_text_file(&self, path: &AbsolutePath) -> Result<String, FileSystemError> {
        if self.unreadable_paths.contains(path.as_path()) {
            return Err(error(path.as_path(), FileSystemErrorKind::PermissionDenied));
        }
        match self.entries.get(path.as_path()) {
            Some(Entry::File(file)) => String::from_utf8(file.contents.clone()).map_err(|_| {
                error(
                    path.as_path(),
                    FileSystemErrorKind::Other("not text".to_string()),
                )
            }),
            Some(_) => Err(error(
                path.as_path(),
                FileSystemErrorKind::Other("not a file".to_string()),
            )),
            None => Err(error(path.as_path(), FileSystemErrorKind::NotFound)),
        }
    }

    fn write_text_file(
        &mut self,
        path: &AbsolutePath,
        contents: &str,
    ) -> Result<(), FileSystemError> {
        if matches!(self.entries.get(path.as_path()), Some(Entry::Directory)) {
            return Err(error(path.as_path(), FileSystemErrorKind::AlreadyExists));
        }
        self.create_parents(path.as_path());
        let file = StoredFile {
            contents: contents.as_bytes().to_vec(),
            last_modified_at: Timestamp::UNIX_EPOCH,
            record: None,
        };
        self.entries
            .insert(path.as_path().to_path_buf(), Entry::File(Arc::new(file)));
        Ok(())
    }

    fn list_directory_names(&self, path: &AbsolutePath) -> Result<Vec<String>, FileSystemError> {
        if !matches!(self.entries.get(path.as_path()), Some(Entry::Directory)) {
            return Err(error(path.as_path(), FileSystemErrorKind::NotFound));
        }
        let mut names: Vec<String> = self
            .entries
            .keys()
            .filter(|key| key.parent() == Some(path.as_path()))
            .filter_map(|key| key.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect();
        names.sort();
        Ok(names)
    }

    fn destination_capabilities(&self, path: &AbsolutePath) -> DestinationCapabilities {
        self.capabilities_by_mount_path
            .iter()
            .filter(|(mount_path, _)| mount_path.contains(path))
            .max_by_key(|(mount_path, _)| mount_path.as_path().components().count())
            .map_or(InMemoryFileSystem::FULL_FEATURED, |(_, capabilities)| {
                *capabilities
            })
    }
}

fn error(path: &Path, kind: FileSystemErrorKind) -> FileSystemError {
    FileSystemError {
        path: path.to_path_buf(),
        kind,
    }
}

/// Joins the components with `/`. `None` for the root itself.
fn to_relative_path(relative: &Path) -> Option<RelativePath> {
    let components: Vec<String> = relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect();
    RelativePath::new(&components.join("/")).ok()
}

impl FileSystem for InMemoryFileSystem {
    fn walk(
        &self,
        root: &AbsolutePath,
    ) -> impl Future<Output = Result<WalkedTree, FileSystemError>> + Send {
        ready(self.on_plugged_in_drives(&[root], |state| state.walk(root)))
    }

    fn copy_file(
        &self,
        source: &AbsolutePath,
        destination: &AbsolutePath,
        progress: UnboundedSender<u64>,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        if let Some(hook) = self.before_copy.lock().unwrap().as_ref() {
            (hook.0)(source);
        }
        ready(self.on_plugged_in_drives(&[source, destination], |state| {
            state.copy_file(source, destination, &progress)
        }))
    }

    fn hard_link(
        &self,
        existing_file: &AbsolutePath,
        link: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        ready(self.on_plugged_in_drives(&[existing_file, link], |state| {
            state.hard_link(existing_file, link)
        }))
    }

    fn create_symbolic_link(
        &self,
        target_path: &str,
        link: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        let entry = Entry::SymbolicLink {
            target_path: target_path.to_string(),
            last_modified_at: Timestamp::UNIX_EPOCH,
        };
        ready(self.on_plugged_in_drives(&[link], |state| state.insert_new(link, entry)))
    }

    fn rename(
        &self,
        from: &AbsolutePath,
        to: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        ready(self.on_plugged_in_drives(&[from, to], |state| state.rename(from, to)))
    }

    fn remove_file(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        ready(self.on_plugged_in_drives(&[path], |state| state.remove_file(path)))
    }

    fn remove_directory_recursively(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        ready(self.on_plugged_in_drives(&[path], |state| state.remove_directory_recursively(path)))
    }

    fn create_directory_all(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        ready(self.on_plugged_in_drives(&[path], |state| state.create_directory_all(path)))
    }

    fn read_text_file(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<String, FileSystemError>> + Send {
        ready(self.on_plugged_in_drives(&[path], |state| state.read_text_file(path)))
    }

    fn write_text_file(
        &self,
        path: &AbsolutePath,
        contents: &str,
    ) -> impl Future<Output = Result<(), FileSystemError>> + Send {
        ready(self.on_plugged_in_drives(&[path], |state| state.write_text_file(path, contents)))
    }

    fn list_directory_names(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<Vec<String>, FileSystemError>> + Send {
        ready(self.on_plugged_in_drives(&[path], |state| state.list_directory_names(path)))
    }

    fn destination_capabilities(
        &self,
        path: &AbsolutePath,
    ) -> impl Future<Output = Result<DestinationCapabilities, FileSystemError>> + Send {
        let state = self.state();
        // The real probe writes into the folder, so a missing folder can't be probed.
        let result = if matches!(state.entries.get(path.as_path()), Some(Entry::Directory)) {
            Ok(state.destination_capabilities(path))
        } else {
            Err(error(path.as_path(), FileSystemErrorKind::NotFound))
        };
        ready(result)
    }

    fn free_space_in_bytes(
        &self,
        _path: &AbsolutePath,
    ) -> impl Future<Output = Result<u64, FileSystemError>> + Send {
        ready(Ok(self.state().free_space_in_bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::file_system_contract::{FileSystemFixture, check_file_system_contract};
    use crate::testing::paths::{absolute_path, at_second};
    use domain::relative_path::RelativePath;
    use tokio::sync::mpsc;

    struct InMemoryFixture {
        file_system: InMemoryFileSystem,
    }

    impl FileSystemFixture for InMemoryFixture {
        type FileSystem = InMemoryFileSystem;

        fn file_system(&self) -> &InMemoryFileSystem {
            &self.file_system
        }

        fn root(&self) -> AbsolutePath {
            absolute_path("/test")
        }

        fn add_file(&self, path: &AbsolutePath, contents: &[u8], last_modified_at: Timestamp) {
            self.file_system.add_file(path, contents, last_modified_at);
        }

        fn add_symbolic_link(&self, path: &AbsolutePath, target_path: &str) {
            self.file_system
                .add_symbolic_link(path, target_path, at_second(0));
        }

        fn read_file(&self, path: &AbsolutePath) -> Option<Vec<u8>> {
            self.file_system.file_contents(path)
        }

        fn can_create_symbolic_links(&self) -> bool {
            true
        }
    }

    fn fixture() -> InMemoryFixture {
        let file_system = InMemoryFileSystem::default();
        file_system.add_directory(&absolute_path("/test"));
        InMemoryFixture { file_system }
    }

    async fn copy(
        file_system: &InMemoryFileSystem,
        source: &str,
        destination: &str,
    ) -> Result<(), FileSystemError> {
        file_system
            .copy_file(
                &absolute_path(source),
                &absolute_path(destination),
                mpsc::unbounded_channel().0,
            )
            .await
    }

    #[tokio::test]
    async fn should_lose_a_drives_files_while_it_is_unplugged_and_get_them_back() {
        let file_system = InMemoryFileSystem::default();
        let file = absolute_path("/media/stick/notes.txt");
        file_system.add_file(&file, b"notes", at_second(0));

        file_system.unplug(&absolute_path("/media/stick"));
        let while_unplugged = file_system
            .write_text_file(&absolute_path("/media/stick/new.txt"), "new")
            .await;
        file_system.plug_in(&absolute_path("/media/stick"));

        assert_eq!(
            while_unplugged.map_err(|error| error.kind),
            Err(FileSystemErrorKind::NotFound)
        );
        assert_eq!(file_system.file_contents(&file), Some(b"notes".to_vec()));
        assert_eq!(
            file_system.file_contents(&absolute_path("/media/stick/new.txt")),
            None
        );
    }

    #[tokio::test]
    async fn should_satisfy_the_file_system_contract() {
        check_file_system_contract(fixture).await;
    }

    #[tokio::test]
    async fn should_share_contents_between_hard_linked_files() {
        let file_system = InMemoryFileSystem::default();
        file_system.add_file(&absolute_path("/previous/a.txt"), b"a", at_second(0));
        file_system.add_file(&absolute_path("/other/a.txt"), b"a", at_second(0));

        file_system
            .hard_link(
                &absolute_path("/previous/a.txt"),
                &absolute_path("/next/a.txt"),
            )
            .await
            .unwrap();

        assert!(file_system.are_hard_linked(
            &absolute_path("/previous/a.txt"),
            &absolute_path("/next/a.txt")
        ));
        assert!(!file_system.are_hard_linked(
            &absolute_path("/previous/a.txt"),
            &absolute_path("/other/a.txt")
        ));
    }

    #[tokio::test]
    async fn should_use_up_free_space_when_copying() {
        let file_system = InMemoryFileSystem::default();
        file_system.set_free_space_in_bytes(100);
        file_system.add_file(&absolute_path("/source/a.bin"), &[0; 30], at_second(0));

        copy(&file_system, "/source/a.bin", "/backup/a.bin")
            .await
            .unwrap();

        let free_space = file_system
            .free_space_in_bytes(&absolute_path("/backup"))
            .await
            .unwrap();
        assert_eq!(free_space, 70);
    }

    #[tokio::test]
    async fn should_fail_to_copy_when_the_destination_is_full() {
        let file_system = InMemoryFileSystem::default();
        file_system.set_free_space_in_bytes(10);
        file_system.add_file(&absolute_path("/source/a.bin"), &[0; 30], at_second(0));

        let error = copy(&file_system, "/source/a.bin", "/backup/a.bin")
            .await
            .unwrap_err();

        assert_eq!(error.kind, FileSystemErrorKind::NoSpaceLeft);
        assert_eq!(
            file_system.file_contents(&absolute_path("/backup/a.bin")),
            None
        );
    }

    #[tokio::test]
    async fn should_report_unreadable_files_separately_when_walking() {
        let file_system = InMemoryFileSystem::default();
        file_system.add_file(&absolute_path("/source/ok.txt"), b"ok", at_second(0));
        file_system.add_file(&absolute_path("/source/mail.pst"), b"locked", at_second(0));
        file_system.make_unreadable(&absolute_path("/source/mail.pst"));

        let walked = file_system.walk(&absolute_path("/source")).await.unwrap();

        assert_eq!(walked.files.len(), 1);
        assert_eq!(walked.unreadable_entries.len(), 1);
        assert_eq!(
            walked.unreadable_entries[0].relative_path,
            RelativePath::new("mail.pst").unwrap()
        );
    }

    #[tokio::test]
    async fn should_refuse_to_copy_an_unreadable_file() {
        let file_system = InMemoryFileSystem::default();
        file_system.add_file(&absolute_path("/source/mail.pst"), b"locked", at_second(0));
        file_system.make_unreadable(&absolute_path("/source/mail.pst"));

        let error = copy(&file_system, "/source/mail.pst", "/backup/mail.pst")
            .await
            .unwrap_err();

        assert_eq!(error.kind, FileSystemErrorKind::PermissionDenied);
    }

    #[tokio::test]
    async fn should_run_the_hook_before_each_copy() {
        let file_system = InMemoryFileSystem::default();
        file_system.add_file(&absolute_path("/source/a.txt"), b"a", at_second(0));
        let copied_sources = std::sync::Arc::new(Mutex::new(Vec::new()));
        let recorder = std::sync::Arc::clone(&copied_sources);
        file_system.run_before_copy(move |source| recorder.lock().unwrap().push(source.clone()));

        copy(&file_system, "/source/a.txt", "/backup/a.txt")
            .await
            .unwrap();

        assert_eq!(
            *copied_sources.lock().unwrap(),
            vec![absolute_path("/source/a.txt")]
        );
    }

    #[tokio::test]
    async fn should_report_capabilities_of_the_drive_holding_the_path() {
        let fat32 = DestinationCapabilities {
            supports_hard_links: false,
            supports_symbolic_links: false,
            maximum_file_size_in_bytes: Some(4 * 1024 * 1024 * 1024 - 1),
        };
        let file_system = InMemoryFileSystem::default();
        file_system.set_capabilities(&absolute_path("/media/usb"), fat32);
        for folder in ["/media/usb/lazymum", "/home/anna"] {
            file_system
                .create_directory_all(&absolute_path(folder))
                .await
                .unwrap();
        }

        let on_usb = file_system
            .destination_capabilities(&absolute_path("/media/usb/lazymum"))
            .await
            .unwrap();
        let elsewhere = file_system
            .destination_capabilities(&absolute_path("/home/anna"))
            .await
            .unwrap();

        assert_eq!(on_usb, fat32);
        assert_eq!(elsewhere, InMemoryFileSystem::FULL_FEATURED);
    }
}
