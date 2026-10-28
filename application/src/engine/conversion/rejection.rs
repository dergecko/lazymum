//! Conversions of use case errors into the reasons the engine reports.

use api::messages::{EntityKind as ApiEntityKind, RejectionReason};
use domain::absolute_path::AbsolutePathError;
use domain::configuration::backup_place::BackupPlaceError;
use domain::configuration::backup_plan::DestinationInsideSource;
use domain::configuration::destination_group::DestinationGroupError;
use domain::configuration::schedule::ScheduleError;
use domain::configuration::source_group::SourceGroupError;
use domain::name::{MAXIMUM_NAME_LENGTH, NameError};

use crate::ports::repository::RepositoryError;
use crate::use_cases::backup_run::BackupRunError;
use crate::use_cases::configuration::ConfigurationError;
use crate::use_cases::drives::DriveError;
use crate::use_cases::{EntityKind, LookupError};

use super::{IntoRejection, ToView};

impl IntoRejection for NameError {
    fn into_rejection(self) -> RejectionReason {
        match self {
            NameError::Empty => RejectionReason::EmptyName,
            NameError::TooLong => RejectionReason::NameTooLong {
                maximum_length: u32::try_from(MAXIMUM_NAME_LENGTH).unwrap_or(u32::MAX),
            },
        }
    }
}

impl IntoRejection for AbsolutePathError {
    fn into_rejection(self) -> RejectionReason {
        match self {
            AbsolutePathError::NotAbsolute(path) => RejectionReason::PathNotAbsolute { path },
            AbsolutePathError::ContainsParentComponent(path) => {
                RejectionReason::PathContainsParentComponent { path }
            }
        }
    }
}

impl IntoRejection for SourceGroupError {
    fn into_rejection(self) -> RejectionReason {
        match self {
            SourceGroupError::NoSourceFolders => RejectionReason::NoSourceFolders,
            SourceGroupError::DuplicateSourceFolder(path) => {
                RejectionReason::DuplicateSourceFolder {
                    path: path.to_view(),
                }
            }
            SourceGroupError::DuplicateSourceName(name) => RejectionReason::DuplicateSourceName {
                name: name.to_string(),
            },
            SourceGroupError::NestedSourceFolder { outer, inner } => {
                RejectionReason::NestedSourceFolder {
                    outer: outer.to_view(),
                    inner: inner.to_view(),
                }
            }
        }
    }
}

impl IntoRejection for DestinationGroupError {
    fn into_rejection(self) -> RejectionReason {
        match self {
            DestinationGroupError::NoDestinations => RejectionReason::NoDestinations,
            DestinationGroupError::DuplicateDestination(destination) => {
                RejectionReason::DuplicateDestination {
                    destination: destination.to_view(),
                }
            }
        }
    }
}

impl IntoRejection for DestinationInsideSource {
    fn into_rejection(self) -> RejectionReason {
        RejectionReason::DestinationInsideSource {
            destination: self.destination.to_view(),
            source_folder: self.source_folder.to_view(),
        }
    }
}

impl IntoRejection for ScheduleError {
    fn into_rejection(self) -> RejectionReason {
        match self {
            ScheduleError::NoWeekdaysSelected => RejectionReason::NoWeekdaysSelected,
        }
    }
}

impl ToView for EntityKind {
    type View = ApiEntityKind;

    fn to_view(&self) -> ApiEntityKind {
        match self {
            EntityKind::SourceGroup => ApiEntityKind::SourceGroup,
            EntityKind::DestinationGroup => ApiEntityKind::DestinationGroup,
            EntityKind::BackupPlace => ApiEntityKind::BackupPlace,
            EntityKind::Plan => ApiEntityKind::Plan,
        }
    }
}

impl IntoRejection for RepositoryError {
    fn into_rejection(self) -> RejectionReason {
        match self {
            RepositoryError::Unavailable(message) => {
                RejectionReason::StorageUnavailable { message }
            }
            RepositoryError::Corrupt(message) => RejectionReason::StorageCorrupt { message },
        }
    }
}

impl IntoRejection for ConfigurationError {
    fn into_rejection(self) -> RejectionReason {
        match self {
            ConfigurationError::NotFound(kind) => RejectionReason::NotFound {
                kind: kind.to_view(),
            },
            ConfigurationError::NameTaken(name) => RejectionReason::NameTaken {
                name: name.as_str().to_string(),
            },
            ConfigurationError::InUse { plan_names } => RejectionReason::InUse {
                plan_names: plan_names
                    .iter()
                    .map(|name| name.as_str().to_string())
                    .collect(),
            },
            ConfigurationError::InvalidSourceGroup(error) => error.into_rejection(),
            ConfigurationError::InvalidDestinationGroup(error) => error.into_rejection(),
            ConfigurationError::DestinationInsideSource(error) => error.into_rejection(),
            ConfigurationError::FolderAlreadySaved(path) => RejectionReason::FolderAlreadySaved {
                path: path.to_view(),
            },
            ConfigurationError::InvalidBackupPlace(BackupPlaceError::NotAFolder) => {
                RejectionReason::NotAFolder
            }
            ConfigurationError::Repository(error) => error.into_rejection(),
        }
    }
}

impl IntoRejection for DriveError {
    fn into_rejection(self) -> RejectionReason {
        match self {
            DriveError::NotMounted(mount_path) => RejectionReason::DriveNotMounted {
                mount_path: mount_path.to_view(),
            },
            DriveError::NameTaken(name) => RejectionReason::NameTaken {
                name: name.as_str().to_string(),
            },
            DriveError::CannotWriteMarker {
                mount_path,
                problem,
            } => RejectionReason::DriveCannotBeMarked {
                mount_path: mount_path.to_view(),
                problem: problem.to_view(),
            },
            DriveError::Repository(error) => error.into_rejection(),
        }
    }
}

impl IntoRejection for LookupError {
    fn into_rejection(self) -> RejectionReason {
        match self {
            LookupError::NotFound(kind) => RejectionReason::NotFound {
                kind: kind.to_view(),
            },
            LookupError::Repository(error) => error.into_rejection(),
        }
    }
}

impl IntoRejection for BackupRunError {
    fn into_rejection(self) -> RejectionReason {
        match self {
            BackupRunError::NotFound(kind) => RejectionReason::NotFound {
                kind: kind.to_view(),
            },
            BackupRunError::Repository(error) => error.into_rejection(),
        }
    }
}

#[cfg(test)]
mod tests {

    use api::messages::{EntityKind as ApiEntityKind, RejectionReason};

    use domain::configuration::backup_plan::DestinationInsideSource;

    use domain::configuration::source_group::SourceGroupError;

    use domain::name::Name;

    use test_case::test_case;

    use super::*;
    use crate::ports::repository::RepositoryError;
    use crate::testing::paths::{absolute_path, path};
    use crate::use_cases::EntityKind;
    use crate::use_cases::configuration::ConfigurationError;
    use api::views::FileProblemView;
    use domain::run::execution_record::FileProblem;

    #[test_case(ConfigurationError::NotFound(EntityKind::Plan), RejectionReason::NotFound { kind: ApiEntityKind::Plan } ; "not found")]
    #[test_case(ConfigurationError::NameTaken(Name::new("Photos").unwrap()), RejectionReason::NameTaken { name: "Photos".to_string() } ; "name taken")]
    #[test_case(ConfigurationError::InUse { plan_names: vec![Name::new("Daily").unwrap()] }, RejectionReason::InUse { plan_names: vec!["Daily".to_string()] } ; "in use")]
    #[test_case(ConfigurationError::InvalidSourceGroup(SourceGroupError::NestedSourceFolder { outer: absolute_path("/home/anna"), inner: absolute_path("/home/anna/photos") }), RejectionReason::NestedSourceFolder { outer: path("/home/anna"), inner: path("/home/anna/photos") } ; "nested source folder")]
    #[test_case(ConfigurationError::DestinationInsideSource(DestinationInsideSource { destination: absolute_path("/home/anna/backups"), source_folder: absolute_path("/home/anna") }), RejectionReason::DestinationInsideSource { destination: path("/home/anna/backups"), source_folder: path("/home/anna") } ; "destination inside source")]
    #[test_case(ConfigurationError::Repository(RepositoryError::Unavailable("database is locked".to_string())), RejectionReason::StorageUnavailable { message: "database is locked".to_string() } ; "storage unavailable")]
    fn should_turn_configuration_errors_into_rejections(
        error: ConfigurationError,
        expected: RejectionReason,
    ) {
        assert_eq!(error.into_rejection(), expected);
    }

    #[test_case(DriveError::NotMounted(absolute_path("/media/stick")), RejectionReason::DriveNotMounted { mount_path: path("/media/stick") } ; "not mounted")]
    #[test_case(DriveError::NameTaken(Name::new("Blue stick").unwrap()), RejectionReason::NameTaken { name: "Blue stick".to_string() } ; "name taken")]
    #[test_case(DriveError::CannotWriteMarker { mount_path: absolute_path("/media/stick"), problem: FileProblem::PermissionDenied }, RejectionReason::DriveCannotBeMarked { mount_path: path("/media/stick"), problem: FileProblemView::PermissionDenied } ; "read only drive")]
    fn should_turn_drive_errors_into_rejections(error: DriveError, expected: RejectionReason) {
        assert_eq!(error.into_rejection(), expected);
    }
}
