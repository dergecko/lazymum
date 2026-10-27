//! Behavior every [`FileSystem`] implementation must show, shared by fakes and real adapters.

use domain::absolute_path::AbsolutePath;
use domain::relative_path::RelativePath;
use domain::snapshot::file_metadata::{FileKind, FileMetadata};
use jiff::Timestamp;
use tokio::sync::mpsc;

use crate::ports::file_system::{FileSystem, FileSystemErrorKind};

/// Gives each contract check a file system with an empty folder and a way to seed and inspect it.
pub trait FileSystemFixture {
    /// The implementation under test.
    type FileSystem: FileSystem;

    /// The implementation under test.
    fn file_system(&self) -> &Self::FileSystem;

    /// An empty folder the checks work in.
    fn root(&self) -> AbsolutePath;

    /// Creates a file with contents and last-modified time, creating missing folders.
    fn add_file(&self, path: &AbsolutePath, contents: &[u8], last_modified_at: Timestamp);

    /// Creates a symbolic link, creating missing folders.
    fn add_symbolic_link(&self, path: &AbsolutePath, target_path: &str);

    /// The contents of a file, or `None` if there is no file at the path.
    fn read_file(&self, path: &AbsolutePath) -> Option<Vec<u8>>;

    /// Whether symbolic links can be created here, e.g. not on Windows without permission.
    fn can_create_symbolic_links(&self) -> bool;
}

/// Runs all contract checks, each on a fresh fixture.
pub async fn check_file_system_contract<F: FileSystemFixture>(create_fixture: impl Fn() -> F) {
    should_walk_files_with_size_and_modification_time(&create_fixture()).await;
    should_walk_symbolic_links_without_following_them(&create_fixture()).await;
    should_fail_to_walk_missing_folder(&create_fixture()).await;
    should_copy_contents_and_modification_time_and_report_progress(&create_fixture()).await;
    should_replace_existing_file_when_copying(&create_fixture()).await;
    should_fail_to_copy_missing_file(&create_fixture()).await;
    should_hard_link_file_with_same_contents_and_time(&create_fixture()).await;
    should_keep_hard_linked_file_when_the_folder_it_was_linked_from_is_removed(&create_fixture())
        .await;
    should_create_symbolic_link_with_target(&create_fixture()).await;
    should_rename_folder_with_its_contents(&create_fixture()).await;
    should_refuse_to_rename_onto_existing_entry(&create_fixture()).await;
    should_remove_file(&create_fixture()).await;
    should_remove_folder_with_its_contents(&create_fixture()).await;
    should_write_text_file_and_read_it_back(&create_fixture()).await;
    should_replace_existing_text_file(&create_fixture()).await;
    should_fail_to_read_missing_text_file(&create_fixture()).await;
    should_list_names_directly_inside_a_folder_sorted(&create_fixture()).await;
    should_report_free_space(&create_fixture()).await;
    should_fail_to_probe_a_missing_folder(&create_fixture()).await;
}

fn path(root: &AbsolutePath, relative: &str) -> AbsolutePath {
    root.join(&relative_path(relative))
}

fn relative_path(text: &str) -> RelativePath {
    RelativePath::new(text).expect("contract paths are valid")
}

fn at_second(second: i64) -> Timestamp {
    Timestamp::from_second(1_774_692_000 + second).expect("contract times are in range")
}

fn regular_file(relative: &str, size_in_bytes: u64, last_modified_at: Timestamp) -> FileMetadata {
    FileMetadata {
        relative_path: relative_path(relative),
        kind: FileKind::RegularFile,
        size_in_bytes,
        last_modified_at,
    }
}

async fn should_walk_files_with_size_and_modification_time<F: FileSystemFixture>(fixture: &F) {
    let root = fixture.root();
    fixture.add_file(&path(&root, "b.txt"), b"bb", at_second(20));
    fixture.add_file(&path(&root, "a/nested/c.txt"), b"ccc", at_second(30));

    let walked = fixture
        .file_system()
        .walk(&root)
        .await
        .expect("walk succeeds");

    assert_eq!(
        walked.files,
        vec![
            regular_file("a/nested/c.txt", 3, at_second(30)),
            regular_file("b.txt", 2, at_second(20)),
        ],
        "all files below the root, sorted, with size and modification time"
    );
    assert_eq!(walked.unreadable_entries, Vec::new());
}

async fn should_walk_symbolic_links_without_following_them<F: FileSystemFixture>(fixture: &F) {
    if !fixture.can_create_symbolic_links() {
        return;
    }
    let root = fixture.root();
    fixture.add_file(&path(&root, "folder/inside.txt"), b"x", at_second(0));
    fixture.add_symbolic_link(&path(&root, "shortcut"), "folder");

    let walked = fixture
        .file_system()
        .walk(&root)
        .await
        .expect("walk succeeds");

    let link = walked
        .files
        .iter()
        .find(|file| file.relative_path == relative_path("shortcut"))
        .expect("the link is listed");
    assert_eq!(
        link.kind,
        FileKind::SymbolicLink {
            target_path: "folder".to_string()
        }
    );
    assert!(
        walked
            .files
            .iter()
            .all(|file| !file.relative_path.as_str().starts_with("shortcut/")),
        "the link's target is not walked through the link"
    );
}

async fn should_fail_to_walk_missing_folder<F: FileSystemFixture>(fixture: &F) {
    let error = fixture
        .file_system()
        .walk(&path(&fixture.root(), "missing"))
        .await
        .expect_err("walking a missing folder fails");

    assert_eq!(error.kind, FileSystemErrorKind::NotFound);
}

async fn should_copy_contents_and_modification_time_and_report_progress<F: FileSystemFixture>(
    fixture: &F,
) {
    let root = fixture.root();
    let contents = vec![7_u8; 10_000];
    fixture.add_file(&path(&root, "source/movie.mkv"), &contents, at_second(40));
    let (progress_sender, mut progress_receiver) = mpsc::unbounded_channel();

    fixture
        .file_system()
        .copy_file(
            &path(&root, "source/movie.mkv"),
            &path(&root, "snapshot/videos/movie.mkv"),
            progress_sender,
        )
        .await
        .expect("copy succeeds");

    assert_eq!(
        fixture.read_file(&path(&root, "snapshot/videos/movie.mkv")),
        Some(contents),
        "contents copied into newly created folders"
    );
    let walked = fixture
        .file_system()
        .walk(&path(&root, "snapshot"))
        .await
        .expect("walk succeeds");
    assert_eq!(
        walked.files,
        vec![regular_file("videos/movie.mkv", 10_000, at_second(40))]
    );
    let mut reported_bytes = 0;
    while let Ok(bytes) = progress_receiver.try_recv() {
        reported_bytes += bytes;
    }
    assert_eq!(reported_bytes, 10_000, "progress adds up to the file size");
}

async fn should_replace_existing_file_when_copying<F: FileSystemFixture>(fixture: &F) {
    let root = fixture.root();
    fixture.add_file(&path(&root, "new.txt"), b"new", at_second(50));
    fixture.add_file(&path(&root, "copy.txt"), b"old contents", at_second(0));

    fixture
        .file_system()
        .copy_file(
            &path(&root, "new.txt"),
            &path(&root, "copy.txt"),
            mpsc::unbounded_channel().0,
        )
        .await
        .expect("copy succeeds");

    assert_eq!(
        fixture.read_file(&path(&root, "copy.txt")),
        Some(b"new".to_vec())
    );
}

async fn should_fail_to_copy_missing_file<F: FileSystemFixture>(fixture: &F) {
    let root = fixture.root();

    let error = fixture
        .file_system()
        .copy_file(
            &path(&root, "missing.txt"),
            &path(&root, "copy.txt"),
            mpsc::unbounded_channel().0,
        )
        .await
        .expect_err("copying a missing file fails");

    assert_eq!(error.kind, FileSystemErrorKind::NotFound);
    assert_eq!(fixture.read_file(&path(&root, "copy.txt")), None);
}

async fn should_hard_link_file_with_same_contents_and_time<F: FileSystemFixture>(fixture: &F) {
    let root = fixture.root();
    fixture.add_file(&path(&root, "previous/notes.txt"), b"notes", at_second(60));

    fixture
        .file_system()
        .hard_link(
            &path(&root, "previous/notes.txt"),
            &path(&root, "next/docs/notes.txt"),
        )
        .await
        .expect("hard link succeeds");

    assert_eq!(
        fixture.read_file(&path(&root, "next/docs/notes.txt")),
        Some(b"notes".to_vec())
    );
    let walked = fixture
        .file_system()
        .walk(&path(&root, "next"))
        .await
        .expect("walk succeeds");
    assert_eq!(
        walked.files,
        vec![regular_file("docs/notes.txt", 5, at_second(60))]
    );
}

/// Pruning the oldest snapshot must not take the files newer snapshots share with it.
async fn should_keep_hard_linked_file_when_the_folder_it_was_linked_from_is_removed<
    F: FileSystemFixture,
>(
    fixture: &F,
) {
    let root = fixture.root();
    fixture.add_file(&path(&root, "oldest/notes.txt"), b"notes", at_second(60));
    fixture
        .file_system()
        .hard_link(
            &path(&root, "oldest/notes.txt"),
            &path(&root, "newest/notes.txt"),
        )
        .await
        .expect("hard link succeeds");

    fixture
        .file_system()
        .remove_directory_recursively(&path(&root, "oldest"))
        .await
        .expect("removing the oldest folder succeeds");

    assert_eq!(fixture.read_file(&path(&root, "oldest/notes.txt")), None);
    assert_eq!(
        fixture.read_file(&path(&root, "newest/notes.txt")),
        Some(b"notes".to_vec())
    );
    let walked = fixture
        .file_system()
        .walk(&path(&root, "newest"))
        .await
        .expect("walk succeeds");
    assert_eq!(
        walked.files,
        vec![regular_file("notes.txt", 5, at_second(60))]
    );
}

async fn should_write_text_file_and_read_it_back<F: FileSystemFixture>(fixture: &F) {
    let root = fixture.root();
    let marker = path(&root, "lazymum/Photos/.lazymum-plan");

    fixture
        .file_system()
        .write_text_file(&marker, "67e55044-10b1-426f-9247-bb680e5fe0c8")
        .await
        .expect("writing succeeds");

    let contents = fixture
        .file_system()
        .read_text_file(&marker)
        .await
        .expect("reading succeeds");
    assert_eq!(contents, "67e55044-10b1-426f-9247-bb680e5fe0c8");
}

async fn should_replace_existing_text_file<F: FileSystemFixture>(fixture: &F) {
    let root = fixture.root();
    let marker = path(&root, ".lazymum-plan");
    fixture.add_file(&marker, b"an older and longer text", at_second(60));

    fixture
        .file_system()
        .write_text_file(&marker, "new")
        .await
        .expect("writing succeeds");

    assert_eq!(fixture.read_file(&marker), Some(b"new".to_vec()));
}

async fn should_fail_to_read_missing_text_file<F: FileSystemFixture>(fixture: &F) {
    let root = fixture.root();

    let error = fixture
        .file_system()
        .read_text_file(&path(&root, "missing.txt"))
        .await
        .expect_err("reading a missing file fails");

    assert_eq!(error.kind, FileSystemErrorKind::NotFound);
}

async fn should_create_symbolic_link_with_target<F: FileSystemFixture>(fixture: &F) {
    if !fixture.can_create_symbolic_links() {
        return;
    }
    let root = fixture.root();

    fixture
        .file_system()
        .create_symbolic_link("../elsewhere.txt", &path(&root, "links/latest"))
        .await
        .expect("creating a symbolic link succeeds");

    let walked = fixture
        .file_system()
        .walk(&root)
        .await
        .expect("walk succeeds");
    assert_eq!(walked.files.len(), 1);
    assert_eq!(
        walked.files[0].kind,
        FileKind::SymbolicLink {
            target_path: "../elsewhere.txt".to_string()
        }
    );
}

async fn should_rename_folder_with_its_contents<F: FileSystemFixture>(fixture: &F) {
    let root = fixture.root();
    fixture.add_file(&path(&root, "snapshot.partial/a/b.txt"), b"b", at_second(0));

    fixture
        .file_system()
        .rename(&path(&root, "snapshot.partial"), &path(&root, "snapshot"))
        .await
        .expect("rename succeeds");

    assert_eq!(
        fixture.read_file(&path(&root, "snapshot/a/b.txt")),
        Some(b"b".to_vec())
    );
    assert_eq!(
        fixture.read_file(&path(&root, "snapshot.partial/a/b.txt")),
        None
    );
}

async fn should_refuse_to_rename_onto_existing_entry<F: FileSystemFixture>(fixture: &F) {
    let root = fixture.root();
    fixture.add_file(&path(&root, "first/a.txt"), b"a", at_second(0));
    fixture.add_file(&path(&root, "second/b.txt"), b"b", at_second(0));

    let error = fixture
        .file_system()
        .rename(&path(&root, "first"), &path(&root, "second"))
        .await
        .expect_err("renaming onto an existing folder fails");

    assert_eq!(error.kind, FileSystemErrorKind::AlreadyExists);
    assert_eq!(
        fixture.read_file(&path(&root, "second/b.txt")),
        Some(b"b".to_vec())
    );
}

async fn should_remove_file<F: FileSystemFixture>(fixture: &F) {
    let root = fixture.root();
    fixture.add_file(&path(&root, "a.txt"), b"a", at_second(0));

    fixture
        .file_system()
        .remove_file(&path(&root, "a.txt"))
        .await
        .expect("removing succeeds");

    assert_eq!(fixture.read_file(&path(&root, "a.txt")), None);
}

async fn should_remove_folder_with_its_contents<F: FileSystemFixture>(fixture: &F) {
    let root = fixture.root();
    fixture.add_file(&path(&root, "old/a/b.txt"), b"b", at_second(0));
    fixture.add_file(&path(&root, "kept.txt"), b"k", at_second(0));

    fixture
        .file_system()
        .remove_directory_recursively(&path(&root, "old"))
        .await
        .expect("removing succeeds");

    let names = fixture
        .file_system()
        .list_directory_names(&root)
        .await
        .expect("listing succeeds");
    assert_eq!(names, vec!["kept.txt".to_string()]);
}

async fn should_list_names_directly_inside_a_folder_sorted<F: FileSystemFixture>(fixture: &F) {
    let root = fixture.root();
    fixture.add_file(
        &path(&root, "2026-03-28T10-00-00+0100/a.txt"),
        b"a",
        at_second(0),
    );
    fixture.add_file(
        &path(&root, "2026-03-27T10-00-00+0100/b.txt"),
        b"b",
        at_second(0),
    );
    fixture
        .file_system()
        .create_directory_all(&path(&root, "2026-03-29T10-00-00+0100.partial"))
        .await
        .expect("creating a folder succeeds");

    let names = fixture
        .file_system()
        .list_directory_names(&root)
        .await
        .expect("listing succeeds");

    assert_eq!(
        names,
        vec![
            "2026-03-27T10-00-00+0100".to_string(),
            "2026-03-28T10-00-00+0100".to_string(),
            "2026-03-29T10-00-00+0100.partial".to_string(),
        ]
    );
}

async fn should_report_free_space<F: FileSystemFixture>(fixture: &F) {
    let free_space = fixture
        .file_system()
        .free_space_in_bytes(&fixture.root())
        .await
        .expect("free space is known");

    assert!(free_space > 0);
}

async fn should_fail_to_probe_a_missing_folder<F: FileSystemFixture>(fixture: &F) {
    let result = fixture
        .file_system()
        .destination_capabilities(&path(&fixture.root(), "missing"))
        .await;

    assert_eq!(
        result.map_err(|error| error.kind),
        Err(FileSystemErrorKind::NotFound)
    );
}
