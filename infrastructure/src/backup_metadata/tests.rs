use std::num::NonZeroU8;
use std::path::Path;

use application::ports::backup_metadata::{BackupMetadata, BackupMetadataError};
use application::testing::backup_metadata_contract::{
    BackupMetadataFixture, check_backup_metadata_contract,
};
use domain::absolute_path::AbsolutePath;
use domain::configuration::retention_policy::RetentionPolicy;
use domain::configuration::sources::SourceName;
use domain::name::Name;
use domain::relative_path::RelativePath;
use domain::snapshot::content_hash::ContentHash;
use domain::snapshot::file_metadata::{FileKind, FileMetadata, Manifest, manifest_file};
use domain::snapshot::plan_folder::marker_file;
use domain::snapshot::plan_marker::PlanMarker;
use domain::snapshot::snapshot_info::snapshot_info_file;
use domain::usb::marker_file::marker_file_on;
use tempfile::TempDir;
use test_case::test_case;
use uuid::Uuid;

use super::JsonBackupMetadata;

const PLAN_ID: &str = "00000000-0000-0000-0000-000000000001";
const COMPUTER_ID: &str = "00000000-0000-0000-0000-000000000007";

/// A temporary folder, deleted when the fixture is dropped.
struct LocalFixture {
    folder: TempDir,
}

impl LocalFixture {
    fn new() -> Self {
        Self {
            folder: tempfile::tempdir().unwrap(),
        }
    }
}

impl BackupMetadataFixture for LocalFixture {
    type BackupMetadata = JsonBackupMetadata;

    fn backup_metadata(&self) -> &JsonBackupMetadata {
        &JsonBackupMetadata
    }

    fn root(&self) -> AbsolutePath {
        AbsolutePath::new(dunce::canonicalize(self.folder.path()).unwrap()).unwrap()
    }

    fn add_file(&self, path: &AbsolutePath, contents: &[u8]) {
        write(path.as_path(), contents);
    }

    fn rename(&self, from: &AbsolutePath, to: &AbsolutePath) {
        std::fs::rename(from.as_path(), to.as_path()).unwrap();
    }
}

fn write(path: &Path, contents: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

#[tokio::test]
async fn should_satisfy_the_backup_metadata_contract() {
    check_backup_metadata_contract(LocalFixture::new).await;
}

#[tokio::test]
async fn should_write_a_plan_marker_as_readable_json() {
    let fixture = LocalFixture::new();
    let marker = PlanMarker {
        plan_id: PLAN_ID.parse().unwrap(),
        plan_name: Some(Name::new("Family photos").unwrap()),
        retention_policy: Some(RetentionPolicy::new(NonZeroU8::new(3).unwrap())),
    };

    JsonBackupMetadata
        .write_plan_marker(&fixture.root(), &marker)
        .await
        .unwrap();

    let written = std::fs::read_to_string(marker_file(&fixture.root()).as_path()).unwrap();
    assert_eq!(
        written,
        format!(
            "{{\n  \"format\": \"lazymum-plan\",\n  \"plan_id\": \"{PLAN_ID}\",\n  \
             \"plan_name\": \"Family photos\",\n  \"version\": 1,\n  \"versions_to_keep\": 3\n}}\n"
        )
    );
}

#[test_case("\u{feff}{\"format\":\"lazymum-plan\",\"version\":1,\"plan_id\":\"{id}\",\"plan_name\":\"Photos\",\"versions_to_keep\":3}", Some("Photos"), Some(3) ; "a byte order mark")]
#[test_case("{\"format\":\"lazymum-plan\",\"version\":1,\"plan_id\":\"{id}\",\"plan_name\":\"Photos\",\"color\":\"blue\"}", Some("Photos"), None ; "unknown keys")]
#[test_case("{\"format\":\"lazymum-plan\",\"version\":1,\"plan_id\":\"{id}\",\"plan_name\":\"  \",\"versions_to_keep\":0}", None, None ; "invalid name and version count")]
#[test_case("{\"format\":\"lazymum-plan\",\"version\":1,\"plan_id\":\"{id}\",\"plan_name\":7,\"versions_to_keep\":\"3\"}", None, None ; "values of the wrong type")]
#[tokio::test]
async fn should_read_a_plan_marker_leniently(
    contents: &str,
    plan_name: Option<&str>,
    versions_to_keep: Option<u8>,
) {
    let fixture = LocalFixture::new();
    let contents = contents.replace("{id}", PLAN_ID);
    write(marker_file(&fixture.root()).as_path(), contents.as_bytes());

    let marker = JsonBackupMetadata
        .read_plan_marker(&fixture.root())
        .await
        .unwrap();

    assert_eq!(marker.plan_id, PLAN_ID.parse().unwrap());
    assert_eq!(marker.plan_name.as_ref().map(Name::as_str), plan_name);
    assert_eq!(
        marker
            .retention_policy
            .map(|policy| policy.versions_to_keep().get()),
        versions_to_keep
    );
}

#[test_case("{\"format\":\"lazymum-snapshot\",\"version\":1,\"computer_id\":\"{id}\",\"computer_name\":\"desktop\",\"sources\":[\"photos\",\"../outside\",3]}", "desktop", &["photos"] ; "unsafe and invalid source names")]
#[test_case("{\"format\":\"lazymum-snapshot\",\"version\":1,\"computer_id\":\"{id}\"}", "Computer", &[] ; "no name and no sources")]
#[tokio::test]
async fn should_read_a_snapshot_info_leniently(
    contents: &str,
    computer_name: &str,
    source_names: &[&str],
) {
    let fixture = LocalFixture::new();
    let contents = contents.replace("{id}", COMPUTER_ID);
    write(
        fixture.root().join(&snapshot_info_file()).as_path(),
        contents.as_bytes(),
    );

    let info = JsonBackupMetadata
        .read_snapshot_info(&fixture.root())
        .await
        .unwrap();

    assert_eq!(info.computer.id, COMPUTER_ID.parse().unwrap());
    assert_eq!(info.computer.name.as_str(), computer_name);
    let expected: Vec<SourceName> = source_names
        .iter()
        .map(|name| SourceName::new(name).unwrap())
        .collect();
    assert_eq!(info.source_names, expected);
}

#[test_case("{\"format\":\"lazymum-drive\",\"version\":2,\"place_id\":\"{id}\"}", BackupMetadataError::UnsupportedVersion("2".to_string()) ; "a newer version")]
#[test_case("{\"format\":\"lazymum-plan\",\"version\":1,\"place_id\":\"{id}\"}", BackupMetadataError::NotLazymumFile ; "another kind of file")]
#[test_case("{\"format\":\"lazymum-drive\",\"place_id\":\"{id}\"}", BackupMetadataError::NotLazymumFile ; "no version")]
#[test_case("{\"format\":\"lazymum-drive\",\"version\":1,\"place_id\":\"photos\"}", BackupMetadataError::NotLazymumFile ; "an id that is no id")]
#[test_case("[1, 2]", BackupMetadataError::NotLazymumFile ; "no object")]
#[tokio::test]
async fn should_refuse_a_drive_marker_it_cannot_read(
    contents: &str,
    expected: BackupMetadataError,
) {
    let fixture = LocalFixture::new();
    let contents = contents.replace("{id}", &Uuid::from_u128(1).to_string());
    write(
        marker_file_on(&fixture.root()).as_path(),
        contents.as_bytes(),
    );

    assert_eq!(
        JsonBackupMetadata.read_drive_marker(&fixture.root()).await,
        Err(expected)
    );
}

const MANIFEST_HEADER: &str = "{\"format\":\"lazymum-manifest\",\"version\":1}";
const BEACH_LINE: &str = "{\"path\":\"photos/beach.jpg\",\"kind\":\"file\",\"size\":9,\"modified\":\"2026-03-28T10:00:00Z\"}";

#[tokio::test]
async fn should_write_one_json_line_per_file() {
    let fixture = LocalFixture::new();
    let link = FileMetadata {
        relative_path: RelativePath::new("photos/latest").unwrap(),
        kind: FileKind::SymbolicLink {
            target_path: "beach.jpg".to_string(),
        },
        size_in_bytes: 9,
        last_modified_at: "2026-03-28T10:00:00Z".parse().unwrap(),
    };
    let mut entries = Manifest::default();
    entries.extend([(link, Some(ContentHash::from_bytes([171; 32])))]);

    JsonBackupMetadata
        .start_manifest(&fixture.root(), &entries)
        .await
        .unwrap();
    JsonBackupMetadata
        .finish_manifest(&fixture.root())
        .await
        .unwrap();

    let written = std::fs::read_to_string(fixture.root().join(&manifest_file()).as_path()).unwrap();
    assert_eq!(
        written,
        format!(
            "{MANIFEST_HEADER}\n{{\"path\":\"photos/latest\",\"kind\":\"link\",\"target\":\"beach.jpg\",\
             \"size\":9,\"modified\":\"2026-03-28T10:00:00Z\",\"hash\":\"{}\"}}\n{{\"complete\":true}}\n",
            "ab".repeat(32)
        )
    );
}

#[test_case(&[BEACH_LINE, "{\"path\":\"photos/do"], Ok(false) ; "a cut-off last line")]
#[test_case(&[BEACH_LINE, "{\"complete\":true}"], Ok(true) ; "a finished manifest")]
#[test_case(&["{\"complete\":true}", BEACH_LINE], Ok(false) ; "files after the closing line")]
#[test_case(&["{\"path\":\"photos/do", BEACH_LINE], Err(BackupMetadataError::NotLazymumFile) ; "a damaged line before the last")]
#[test_case(&["{\"path\":\"../outside\",\"kind\":\"file\",\"size\":1,\"modified\":\"2026-03-28T10:00:00Z\"}", BEACH_LINE], Err(BackupMetadataError::NotLazymumFile) ; "a path outside the snapshot")]
#[tokio::test]
async fn should_read_what_a_manifest_holds(
    lines: &[&str],
    expected: Result<bool, BackupMetadataError>,
) {
    let fixture = LocalFixture::new();
    let contents = format!("{MANIFEST_HEADER}\n{}", lines.join("\n"));
    write(
        fixture.root().join(&manifest_file()).as_path(),
        contents.as_bytes(),
    );

    let recorded = JsonBackupMetadata.read_manifest(&fixture.root()).await;

    assert_eq!(
        recorded.map(|recorded| recorded.is_complete),
        expected,
        "{contents}"
    );
}
