use std::path::Path;
use std::sync::OnceLock;

use application::ports::file_system::{FileSystem, FileSystemErrorKind};
use application::testing::file_system_contract::{FileSystemFixture, check_file_system_contract};
use domain::absolute_path::AbsolutePath;
use domain::relative_path::RelativePath;
use filetime::FileTime;
use jiff::Timestamp;
use tempfile::TempDir;
use tokio::sync::mpsc;

use super::LocalFileSystem;

/// A temporary folder, deleted when the fixture is dropped.
struct LocalFixture {
    file_system: LocalFileSystem,
    folder: TempDir,
}

impl LocalFixture {
    fn new() -> Self {
        Self {
            file_system: LocalFileSystem,
            folder: tempfile::tempdir().unwrap(),
        }
    }

    fn path(&self, relative: &str) -> AbsolutePath {
        self.root().join(&RelativePath::new(relative).unwrap())
    }
}

fn create_parent(path: &Path) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
}

/// Whether this machine lets the current user create symbolic links, e.g. not on Windows without permission.
fn symbolic_links_are_allowed() -> bool {
    static ALLOWED: OnceLock<bool> = OnceLock::new();
    *ALLOWED.get_or_init(|| {
        let folder = tempfile::tempdir().unwrap();
        create_symbolic_link("target", &folder.path().join("link")).is_ok()
    })
}

fn create_symbolic_link(target_path: &str, link: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target_path, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target_path, link)
    }
}

impl FileSystemFixture for LocalFixture {
    type FileSystem = LocalFileSystem;

    fn file_system(&self) -> &LocalFileSystem {
        &self.file_system
    }

    fn root(&self) -> AbsolutePath {
        AbsolutePath::new(dunce::canonicalize(self.folder.path()).unwrap()).unwrap()
    }

    fn add_file(&self, path: &AbsolutePath, contents: &[u8], last_modified_at: Timestamp) {
        create_parent(path.as_path());
        std::fs::write(path.as_path(), contents).unwrap();
        let modified = FileTime::from_unix_time(last_modified_at.as_second(), 0);
        filetime::set_file_mtime(path.as_path(), modified).unwrap();
    }

    fn add_symbolic_link(&self, path: &AbsolutePath, target_path: &str) {
        create_parent(path.as_path());
        create_symbolic_link(target_path, path.as_path()).unwrap();
    }

    fn read_file(&self, path: &AbsolutePath) -> Option<Vec<u8>> {
        std::fs::read(path.as_path()).ok()
    }

    fn can_create_symbolic_links(&self) -> bool {
        symbolic_links_are_allowed()
    }
}

#[tokio::test]
async fn should_satisfy_the_file_system_contract() {
    check_file_system_contract(LocalFixture::new).await;
}

#[tokio::test]
async fn should_stop_copying_and_leave_no_file_when_nobody_waits_for_progress() {
    let fixture = LocalFixture::new();
    fixture.add_file(
        &fixture.path("big.bin"),
        &vec![7; 5 * 1024 * 1024],
        Timestamp::UNIX_EPOCH,
    );
    let (progress_sender, progress_receiver) = mpsc::unbounded_channel();
    drop(progress_receiver);

    let result = fixture
        .file_system
        .copy_file(
            &fixture.path("big.bin"),
            &fixture.path("copy/big.bin"),
            progress_sender,
        )
        .await;

    assert!(result.is_err(), "a copy nobody watches is abandoned");
    let leftovers = std::fs::read_dir(fixture.path("copy").as_path())
        .map(|entries| entries.count())
        .unwrap_or(0);
    assert_eq!(
        leftovers, 0,
        "neither the copy nor its temporary file remain"
    );
}

#[tokio::test]
async fn should_report_progress_in_chunks_while_copying() {
    let fixture = LocalFixture::new();
    fixture.add_file(
        &fixture.path("big.bin"),
        &vec![7; 3 * 1024 * 1024 + 5],
        Timestamp::UNIX_EPOCH,
    );
    let (progress_sender, mut progress_receiver) = mpsc::unbounded_channel();

    fixture
        .file_system
        .copy_file(
            &fixture.path("big.bin"),
            &fixture.path("copy.bin"),
            progress_sender,
        )
        .await
        .unwrap();

    let mut chunks = Vec::new();
    while let Ok(bytes) = progress_receiver.try_recv() {
        chunks.push(bytes);
    }
    assert_eq!(chunks.len(), 4, "{chunks:?}");
    assert_eq!(chunks.iter().sum::<u64>(), 3 * 1024 * 1024 + 5);
}

#[tokio::test]
async fn should_find_hard_links_supported_on_the_test_folder() {
    let fixture = LocalFixture::new();

    let capabilities = fixture
        .file_system
        .destination_capabilities(&fixture.root())
        .await
        .unwrap();

    assert!(capabilities.supports_hard_links);
    assert_eq!(
        capabilities.supports_symbolic_links,
        symbolic_links_are_allowed()
    );
    let leftovers = fixture
        .file_system
        .list_directory_names(&fixture.root())
        .await
        .unwrap();
    assert_eq!(
        leftovers,
        Vec::<String>::new(),
        "the probe cleans up after itself"
    );
}

#[tokio::test]
async fn should_report_free_space_of_the_test_folder() {
    let fixture = LocalFixture::new();

    let free_space = fixture
        .file_system
        .free_space_in_bytes(&fixture.root())
        .await
        .unwrap();

    assert!(free_space > 0);
}

#[tokio::test]
async fn should_ask_the_folder_itself_for_free_space_instead_of_the_drive_list() {
    let fixture = LocalFixture::new();

    let error = fixture
        .file_system
        .free_space_in_bytes(&fixture.path("missing"))
        .await
        .unwrap_err();

    assert_eq!(error.kind, FileSystemErrorKind::NotFound);
}

#[tokio::test]
async fn should_report_a_missing_file_as_not_found() {
    let fixture = LocalFixture::new();

    let error = fixture
        .file_system
        .remove_file(&fixture.path("missing.txt"))
        .await
        .unwrap_err();

    assert_eq!(error.kind, FileSystemErrorKind::NotFound);
}
