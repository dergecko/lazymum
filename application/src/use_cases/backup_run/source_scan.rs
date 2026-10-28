//! Reading the source folders and placing their files inside the snapshot.

use std::collections::HashMap;

use domain::absolute_path::AbsolutePath;
use domain::configuration::source_group::SourceGroup;
use domain::relative_path::RelativePath;
use domain::run::execution_record::FailedFile;
use domain::snapshot::file_metadata::FileMetadata;

use super::BackupRun;
use crate::ports::Ports;
use crate::ports::file_system::FileSystem;

/// Source files with their snapshot paths, and where each one is read from.
#[derive(Default)]
pub(super) struct SourceFiles {
    pub(super) files: Vec<FileMetadata>,
    pub(super) source_paths: HashMap<RelativePath, AbsolutePath>,
    pub(super) failed_files: Vec<FailedFile>,
}

impl<P: Ports> BackupRun<P> {
    /// Walks every source folder. Each one is stored under its name, the same on every computer.
    pub(super) async fn collect_source_files(&self, source_group: &SourceGroup) -> SourceFiles {
        let mut sources = SourceFiles::default();
        for source in source_group.sources() {
            let source_folder = &source.folder;
            let prefix = source.name.as_folder();
            let in_snapshot = |relative_path: &RelativePath| prefix.join(relative_path);
            match self.ports.file_system().walk(source_folder).await {
                Ok(walked) => {
                    for file in walked.files {
                        let snapshot_path = in_snapshot(&file.relative_path);
                        sources.source_paths.insert(
                            snapshot_path.clone(),
                            source_folder.join(&file.relative_path),
                        );
                        sources.files.push(FileMetadata {
                            relative_path: snapshot_path,
                            ..file
                        });
                    }
                    sources
                        .failed_files
                        .extend(
                            walked
                                .unreadable_entries
                                .into_iter()
                                .map(|entry| FailedFile {
                                    relative_path: in_snapshot(&entry.relative_path),
                                    problem: entry.kind.into(),
                                }),
                        );
                }
                Err(error) => sources.failed_files.push(FailedFile {
                    relative_path: prefix.clone(),
                    problem: error.kind.into(),
                }),
            }
        }
        sources
    }
}
