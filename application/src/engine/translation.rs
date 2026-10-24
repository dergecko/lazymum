//! Translation between `api` messages and domain types at the engine's boundary.
//!
//! The layers never share types, so every value crossing the boundary is converted here.

use std::num::NonZeroU8;
use std::path::PathBuf;

use api::ids as api_ids;
use api::messages::{EntityKind as ApiEntityKind, RejectionReason};
use api::views::{
    CannotStoreReasonView, DestinationGroupView, DestinationView, FailedFileView, FailureView,
    FileProblemView, HistoryEntryView, OutcomeView, PlanSettingsView, PlanView, ProgressView,
    ScheduleView, SkipReasonView, SourceGroupView, StatisticsView, TimeOfDayView, TriggerView,
    WeekdayView,
};
use domain::absolute_path::{AbsolutePath, AbsolutePathError};
use domain::configuration::backup_plan::{BackupPlan, DestinationInsideSource};
use domain::configuration::destination_group::{
    Destination, DestinationGroup, DestinationGroupError,
};
use domain::configuration::retention_policy::RetentionPolicy;
use domain::configuration::schedule::{Schedule, ScheduleError, Weekdays};
use domain::configuration::source_group::{SourceGroup, SourceGroupError};
use domain::ids as domain_ids;
use domain::name::{MAXIMUM_NAME_LENGTH, Name, NameError};
use domain::relative_path::RelativePath;
use domain::run::execution_record::{
    ExecutionRecord, FailedFile, FailureReason, FileProblem, RunOutcome, RunStatistics, RunTrigger,
    SkipReason,
};
use domain::run::progress::Progress;
use domain::snapshot::change_plan::CannotStoreReason;
use jiff::civil::{Time, Weekday};

use crate::ports::repository::RepositoryError;
use crate::use_cases::EntityKind;
use crate::use_cases::backup_run::BackupRunError;
use crate::use_cases::configuration::{ConfigurationError, PlanSettings};

/// Turns a domain value into what the user interface shows.
pub(crate) trait ToView {
    type View;

    fn to_view(&self) -> Self::View;
}

/// Turns user input into a domain value, rejecting what the domain doesn't allow.
pub(crate) trait TryIntoDomain {
    type Domain;

    fn try_into_domain(self) -> Result<Self::Domain, RejectionReason>;
}

/// Turns input that is always valid, like an id, into its domain value.
pub(crate) trait IntoDomain {
    type Domain;

    fn into_domain(self) -> Self::Domain;
}

/// Turns an error into the reason the engine reports to the user interface.
pub(crate) trait IntoRejection {
    fn into_rejection(self) -> RejectionReason;
}

macro_rules! translate_id {
    ($id:ident) => {
        impl IntoDomain for api_ids::$id {
            type Domain = domain_ids::$id;

            fn into_domain(self) -> Self::Domain {
                domain_ids::$id::from_uuid(self.0)
            }
        }

        impl ToView for domain_ids::$id {
            type View = api_ids::$id;

            fn to_view(&self) -> Self::View {
                api_ids::$id(self.as_uuid())
            }
        }
    };
}

translate_id!(SourceGroupId);
translate_id!(DestinationGroupId);
translate_id!(BackupPlanId);
translate_id!(DeviceId);
translate_id!(ExecutionRecordId);

impl<T: TryIntoDomain> TryIntoDomain for Vec<T> {
    type Domain = Vec<T::Domain>;

    fn try_into_domain(self) -> Result<Self::Domain, RejectionReason> {
        self.into_iter()
            .map(TryIntoDomain::try_into_domain)
            .collect()
    }
}

impl<T: ToView> ToView for [T] {
    type View = Vec<T::View>;

    fn to_view(&self) -> Self::View {
        self.iter().map(ToView::to_view).collect()
    }
}

// Names and paths.

impl TryIntoDomain for String {
    type Domain = Name;

    fn try_into_domain(self) -> Result<Name, RejectionReason> {
        Name::new(&self).map_err(IntoRejection::into_rejection)
    }
}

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

impl TryIntoDomain for PathBuf {
    type Domain = AbsolutePath;

    fn try_into_domain(self) -> Result<AbsolutePath, RejectionReason> {
        AbsolutePath::new(self).map_err(IntoRejection::into_rejection)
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

impl ToView for AbsolutePath {
    type View = PathBuf;

    fn to_view(&self) -> PathBuf {
        self.as_path().to_path_buf()
    }
}

// Groups and destinations.

impl TryIntoDomain for DestinationView {
    type Domain = Destination;

    fn try_into_domain(self) -> Result<Destination, RejectionReason> {
        Ok(match self {
            DestinationView::LocalFolder { path } => Destination::LocalFolder {
                path: path.try_into_domain()?,
            },
            DestinationView::UsbDrive {
                device_id,
                subfolder,
            } => Destination::UsbDrive {
                device_id: device_id.into_domain(),
                subfolder: subfolder
                    .map(|subfolder| match RelativePath::new(&subfolder) {
                        Ok(relative_path) => Ok(relative_path),
                        Err(_) => Err(RejectionReason::InvalidSubfolder { subfolder }),
                    })
                    .transpose()?,
            },
        })
    }
}

impl ToView for Destination {
    type View = DestinationView;

    fn to_view(&self) -> DestinationView {
        match self {
            Destination::LocalFolder { path } => DestinationView::LocalFolder {
                path: path.to_view(),
            },
            Destination::UsbDrive {
                device_id,
                subfolder,
            } => DestinationView::UsbDrive {
                device_id: device_id.to_view(),
                subfolder: subfolder
                    .as_ref()
                    .map(|subfolder| subfolder.as_str().to_string()),
            },
        }
    }
}

impl ToView for SourceGroup {
    type View = SourceGroupView;

    fn to_view(&self) -> SourceGroupView {
        SourceGroupView {
            id: self.id().to_view(),
            name: self.name().as_str().to_string(),
            source_folders: self.source_folders().to_view(),
        }
    }
}

impl ToView for DestinationGroup {
    type View = DestinationGroupView;

    fn to_view(&self) -> DestinationGroupView {
        DestinationGroupView {
            id: self.id().to_view(),
            name: self.name().as_str().to_string(),
            destinations: self.destinations().to_view(),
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

// Schedules and plans.

impl TryIntoDomain for TimeOfDayView {
    type Domain = Time;

    fn try_into_domain(self) -> Result<Time, RejectionReason> {
        let invalid = || RejectionReason::InvalidTimeOfDay {
            hour: self.hour,
            minute: self.minute,
        };
        let hour = i8::try_from(self.hour).map_err(|_| invalid())?;
        let minute = i8::try_from(self.minute).map_err(|_| invalid())?;
        Time::new(hour, minute, 0, 0).map_err(|_| invalid())
    }
}

impl ToView for Time {
    type View = TimeOfDayView;

    fn to_view(&self) -> TimeOfDayView {
        TimeOfDayView {
            hour: u8::try_from(self.hour()).unwrap_or_default(),
            minute: u8::try_from(self.minute()).unwrap_or_default(),
        }
    }
}

impl IntoDomain for WeekdayView {
    type Domain = Weekday;

    fn into_domain(self) -> Weekday {
        match self {
            WeekdayView::Monday => Weekday::Monday,
            WeekdayView::Tuesday => Weekday::Tuesday,
            WeekdayView::Wednesday => Weekday::Wednesday,
            WeekdayView::Thursday => Weekday::Thursday,
            WeekdayView::Friday => Weekday::Friday,
            WeekdayView::Saturday => Weekday::Saturday,
            WeekdayView::Sunday => Weekday::Sunday,
        }
    }
}

impl ToView for Weekday {
    type View = WeekdayView;

    fn to_view(&self) -> WeekdayView {
        match self {
            Weekday::Monday => WeekdayView::Monday,
            Weekday::Tuesday => WeekdayView::Tuesday,
            Weekday::Wednesday => WeekdayView::Wednesday,
            Weekday::Thursday => WeekdayView::Thursday,
            Weekday::Friday => WeekdayView::Friday,
            Weekday::Saturday => WeekdayView::Saturday,
            Weekday::Sunday => WeekdayView::Sunday,
        }
    }
}

impl TryIntoDomain for ScheduleView {
    type Domain = Schedule;

    fn try_into_domain(self) -> Result<Schedule, RejectionReason> {
        Ok(match self {
            ScheduleView::Daily { time_of_day } => Schedule::Daily {
                time_of_day: time_of_day.try_into_domain()?,
            },
            ScheduleView::Weekly {
                weekdays,
                time_of_day,
            } => Schedule::Weekly {
                weekdays: Weekdays::new(weekdays.into_iter().map(IntoDomain::into_domain))
                    .map_err(IntoRejection::into_rejection)?,
                time_of_day: time_of_day.try_into_domain()?,
            },
            ScheduleView::EveryNumberOfHours { hours } => Schedule::EveryNumberOfHours {
                hours: NonZeroU8::new(hours).ok_or(RejectionReason::ZeroHourInterval)?,
            },
        })
    }
}

impl IntoRejection for ScheduleError {
    fn into_rejection(self) -> RejectionReason {
        match self {
            ScheduleError::NoWeekdaysSelected => RejectionReason::NoWeekdaysSelected,
        }
    }
}

impl ToView for Schedule {
    type View = ScheduleView;

    fn to_view(&self) -> ScheduleView {
        match self {
            Schedule::Daily { time_of_day } => ScheduleView::Daily {
                time_of_day: time_of_day.to_view(),
            },
            Schedule::Weekly {
                weekdays,
                time_of_day,
            } => ScheduleView::Weekly {
                weekdays: weekdays.iter().map(|weekday| weekday.to_view()).collect(),
                time_of_day: time_of_day.to_view(),
            },
            Schedule::EveryNumberOfHours { hours } => {
                ScheduleView::EveryNumberOfHours { hours: hours.get() }
            }
        }
    }
}

impl TryIntoDomain for PlanSettingsView {
    type Domain = PlanSettings;

    fn try_into_domain(self) -> Result<PlanSettings, RejectionReason> {
        let versions_to_keep =
            NonZeroU8::new(self.versions_to_keep).ok_or(RejectionReason::ZeroVersionsToKeep)?;
        Ok(PlanSettings {
            name: self.name.try_into_domain()?,
            source_group_id: self.source_group_id.into_domain(),
            destination_group_id: self.destination_group_id.into_domain(),
            schedule: self
                .schedule
                .map(TryIntoDomain::try_into_domain)
                .transpose()?,
            retention_policy: RetentionPolicy::new(versions_to_keep),
        })
    }
}

impl ToView for BackupPlan {
    type View = PlanView;

    fn to_view(&self) -> PlanView {
        PlanView {
            id: self.id().to_view(),
            settings: PlanSettingsView {
                name: self.name().as_str().to_string(),
                source_group_id: self.source_group_id().to_view(),
                destination_group_id: self.destination_group_id().to_view(),
                schedule: self.schedule().map(ToView::to_view),
                versions_to_keep: self.retention_policy().versions_to_keep().get(),
            },
            is_enabled: self.is_enabled(),
        }
    }
}

// History and progress.

impl ToView for RunTrigger {
    type View = TriggerView;

    fn to_view(&self) -> TriggerView {
        match self {
            RunTrigger::Manual => TriggerView::Manual,
            RunTrigger::Schedule => TriggerView::Schedule,
            RunTrigger::UsbDrive => TriggerView::UsbDrive,
        }
    }
}

impl ToView for CannotStoreReason {
    type View = CannotStoreReasonView;

    fn to_view(&self) -> CannotStoreReasonView {
        match *self {
            CannotStoreReason::ExceedsMaximumFileSize {
                maximum_file_size_in_bytes,
            } => CannotStoreReasonView::ExceedsMaximumFileSize {
                maximum_file_size_in_bytes,
            },
            CannotStoreReason::SymbolicLinksNotSupported => {
                CannotStoreReasonView::SymbolicLinksNotSupported
            }
        }
    }
}

impl ToView for FileProblem {
    type View = FileProblemView;

    fn to_view(&self) -> FileProblemView {
        match self {
            FileProblem::PermissionDenied => FileProblemView::PermissionDenied,
            FileProblem::NotFound => FileProblemView::NotFound,
            FileProblem::NoSpaceLeft => FileProblemView::NoSpaceLeft,
            FileProblem::AlreadyExists => FileProblemView::AlreadyExists,
            FileProblem::CannotStore(reason) => FileProblemView::CannotStore {
                reason: reason.to_view(),
            },
            FileProblem::Other(message) => FileProblemView::Other {
                message: message.clone(),
            },
        }
    }
}

impl ToView for FailedFile {
    type View = FailedFileView;

    fn to_view(&self) -> FailedFileView {
        FailedFileView {
            relative_path: self.relative_path.as_str().to_string(),
            problem: self.problem.to_view(),
        }
    }
}

impl ToView for FailureReason {
    type View = FailureView;

    fn to_view(&self) -> FailureView {
        match self {
            FailureReason::InsufficientSpace(insufficient) => FailureView::InsufficientSpace {
                required_bytes: insufficient.required_bytes,
                available_bytes: insufficient.available_bytes,
            },
            FailureReason::DestinationUnreachable => FailureView::DestinationUnreachable,
            FailureReason::DeviceRemoved => FailureView::DeviceRemoved,
            FailureReason::DestinationInsideSource(inside) => {
                FailureView::DestinationInsideSource {
                    destination: inside.destination.to_view(),
                    source_folder: inside.source_folder.to_view(),
                }
            }
            FailureReason::FileSystem { path, problem } => FailureView::FileSystem {
                path: path.clone(),
                problem: problem.to_view(),
            },
        }
    }
}

impl ToView for SkipReason {
    type View = SkipReasonView;

    fn to_view(&self) -> SkipReasonView {
        match self {
            SkipReason::AlreadyRunning => SkipReasonView::AlreadyRunning,
        }
    }
}

impl ToView for RunOutcome {
    type View = OutcomeView;

    fn to_view(&self) -> OutcomeView {
        match self {
            RunOutcome::Success => OutcomeView::Success,
            RunOutcome::PartialFailure { failed_files } => OutcomeView::PartialFailure {
                failed_files: failed_files.to_view(),
            },
            RunOutcome::Failed(reason) => OutcomeView::Failed {
                reason: reason.to_view(),
            },
            RunOutcome::Stopped => OutcomeView::Stopped,
            RunOutcome::Interrupted => OutcomeView::Interrupted,
            RunOutcome::Skipped(reason) => OutcomeView::Skipped {
                reason: reason.to_view(),
            },
        }
    }
}

impl ToView for RunStatistics {
    type View = StatisticsView;

    fn to_view(&self) -> StatisticsView {
        StatisticsView {
            files_added: self.change_counts.files_added,
            files_changed: self.change_counts.files_changed,
            files_deleted: self.change_counts.files_deleted,
            files_unchanged: self.change_counts.files_unchanged,
            bytes_copied: self.bytes_copied,
        }
    }
}

impl ToView for ExecutionRecord {
    type View = HistoryEntryView;

    fn to_view(&self) -> HistoryEntryView {
        HistoryEntryView {
            id: self.id().to_view(),
            plan_id: self.plan_id().to_view(),
            destination: self.destination().map(ToView::to_view),
            trigger: self.trigger().to_view(),
            started_at: self.started_at(),
            finished_at: self.finished_at(),
            resumed_from: self.resumed_from().map(|id| id.to_view()),
            outcome: self.outcome().map(ToView::to_view),
            statistics: self.statistics().map(|statistics| statistics.to_view()),
        }
    }
}

impl ToView for Progress {
    type View = ProgressView;

    fn to_view(&self) -> ProgressView {
        ProgressView {
            files_completed: self.files_completed,
            total_files: self.total_files,
            bytes_copied: self.bytes_copied,
            total_bytes: self.total_bytes,
            percent_complete: self.percent_complete,
            estimated_time_remaining_in_seconds: self
                .estimated_time_remaining
                .map(|remaining| u64::try_from(remaining.as_secs()).unwrap_or(0)),
        }
    }
}

// Errors of the use cases.

impl ToView for EntityKind {
    type View = ApiEntityKind;

    fn to_view(&self) -> ApiEntityKind {
        match self {
            EntityKind::SourceGroup => ApiEntityKind::SourceGroup,
            EntityKind::DestinationGroup => ApiEntityKind::DestinationGroup,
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
            ConfigurationError::Repository(error) => error.into_rejection(),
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
    use std::num::NonZeroU8;
    use std::path::PathBuf;

    use api::ids as api_ids;
    use api::messages::{EntityKind as ApiEntityKind, RejectionReason};
    use api::views::{
        CannotStoreReasonView, DestinationView, FailedFileView, FileProblemView, HistoryEntryView,
        OutcomeView, PlanSettingsView, ProgressView, ScheduleView, StatisticsView, TimeOfDayView,
        TriggerView, WeekdayView,
    };
    use domain::absolute_path::AbsolutePath;
    use domain::configuration::backup_plan::DestinationInsideSource;
    use domain::configuration::destination_group::Destination;
    use domain::configuration::schedule::{Schedule, Weekdays};
    use domain::configuration::source_group::SourceGroupError;
    use domain::ids::{BackupPlanId, ExecutionRecordId};
    use domain::name::Name;
    use domain::relative_path::RelativePath;
    use domain::run::execution_record::{
        ExecutionRecord, FailedFile, FileProblem, RunOutcome, RunStatistics, RunTrigger,
    };
    use domain::run::progress::Progress;
    use domain::snapshot::change_plan::{CannotStoreReason, ChangeCounts};
    use jiff::civil::{Weekday, time};
    use jiff::{SignedDuration, Timestamp};
    use test_case::test_case;
    use uuid::Uuid;

    use super::*;
    use crate::ports::repository::RepositoryError;
    use crate::use_cases::EntityKind;
    use crate::use_cases::configuration::ConfigurationError;

    fn path(unix_style_path: &str) -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(format!("C:{unix_style_path}"))
        } else {
            PathBuf::from(unix_style_path)
        }
    }

    fn absolute_path(unix_style_path: &str) -> AbsolutePath {
        AbsolutePath::new(path(unix_style_path)).unwrap()
    }

    fn settings() -> PlanSettingsView {
        PlanSettingsView {
            name: "Daily photos".to_string(),
            source_group_id: api_ids::SourceGroupId(Uuid::from_u128(1)),
            destination_group_id: api_ids::DestinationGroupId(Uuid::from_u128(2)),
            schedule: Some(ScheduleView::Weekly {
                weekdays: vec![WeekdayView::Monday, WeekdayView::Friday],
                time_of_day: TimeOfDayView {
                    hour: 8,
                    minute: 30,
                },
            }),
            versions_to_keep: 3,
        }
    }

    #[test]
    fn should_translate_valid_plan_settings_into_domain_values() {
        let translated = settings().try_into_domain().unwrap();

        assert_eq!(translated.name, Name::new("Daily photos").unwrap());
        assert_eq!(translated.source_group_id.as_uuid(), Uuid::from_u128(1));
        assert_eq!(
            translated.destination_group_id.as_uuid(),
            Uuid::from_u128(2)
        );
        assert_eq!(
            translated.schedule,
            Some(Schedule::Weekly {
                weekdays: Weekdays::new([Weekday::Monday, Weekday::Friday]).unwrap(),
                time_of_day: time(8, 30, 0, 0),
            })
        );
        assert_eq!(translated.retention_policy.versions_to_keep().get(), 3);
    }

    #[test_case(Schedule::Daily { time_of_day: time(23, 59, 0, 0) } ; "daily")]
    #[test_case(Schedule::Weekly { weekdays: Weekdays::new([Weekday::Tuesday, Weekday::Sunday]).unwrap(), time_of_day: time(6, 0, 0, 0) } ; "weekly")]
    #[test_case(Schedule::EveryNumberOfHours { hours: NonZeroU8::new(6).unwrap() } ; "every number of hours")]
    fn should_keep_a_schedule_unchanged_through_its_view(schedule: Schedule) {
        assert_eq!(schedule.to_view().try_into_domain(), Ok(schedule));
    }

    #[test_case(PlanSettingsView { name: "  ".to_string(), ..settings() }, RejectionReason::EmptyName ; "empty name")]
    #[test_case(PlanSettingsView { name: "x".repeat(101), ..settings() }, RejectionReason::NameTooLong { maximum_length: 100 } ; "name too long")]
    #[test_case(PlanSettingsView { schedule: Some(ScheduleView::Daily { time_of_day: TimeOfDayView { hour: 24, minute: 0 } }), ..settings() }, RejectionReason::InvalidTimeOfDay { hour: 24, minute: 0 } ; "hour out of range")]
    #[test_case(PlanSettingsView { schedule: Some(ScheduleView::Daily { time_of_day: TimeOfDayView { hour: 200, minute: 0 } }), ..settings() }, RejectionReason::InvalidTimeOfDay { hour: 200, minute: 0 } ; "hour beyond a signed byte")]
    #[test_case(PlanSettingsView { schedule: Some(ScheduleView::Weekly { weekdays: Vec::new(), time_of_day: TimeOfDayView { hour: 8, minute: 0 } }), ..settings() }, RejectionReason::NoWeekdaysSelected ; "weekly without weekdays")]
    #[test_case(PlanSettingsView { schedule: Some(ScheduleView::EveryNumberOfHours { hours: 0 }), ..settings() }, RejectionReason::ZeroHourInterval ; "zero hour interval")]
    #[test_case(PlanSettingsView { versions_to_keep: 0, ..settings() }, RejectionReason::ZeroVersionsToKeep ; "zero versions")]
    fn should_reject_invalid_plan_settings(settings: PlanSettingsView, expected: RejectionReason) {
        assert_eq!(settings.try_into_domain().map(|_| ()), Err(expected));
    }

    #[test]
    fn should_reject_relative_folder() {
        assert_eq!(
            vec![PathBuf::from("photos")].try_into_domain(),
            Err(RejectionReason::PathNotAbsolute {
                path: PathBuf::from("photos")
            })
        );
    }

    #[test]
    fn should_reject_folder_with_parent_component() {
        let folder = path("/home/anna/../bob");

        assert_eq!(
            folder.clone().try_into_domain(),
            Err(RejectionReason::PathContainsParentComponent { path: folder })
        );
    }

    #[test]
    fn should_reject_usb_subfolder_leaving_the_drive() {
        let destination = DestinationView::UsbDrive {
            device_id: api_ids::DeviceId(Uuid::from_u128(4)),
            subfolder: Some("../outside".to_string()),
        };

        assert_eq!(
            destination.try_into_domain(),
            Err(RejectionReason::InvalidSubfolder {
                subfolder: "../outside".to_string()
            })
        );
    }

    #[test]
    fn should_keep_a_destination_unchanged_through_its_view() {
        let destinations = [
            Destination::LocalFolder {
                path: absolute_path("/mnt/nas"),
            },
            Destination::UsbDrive {
                device_id: domain::ids::DeviceId::from_uuid(Uuid::from_u128(4)),
                subfolder: Some(RelativePath::new("backups/anna").unwrap()),
            },
        ];

        for destination in destinations {
            assert_eq!(destination.to_view().try_into_domain(), Ok(destination));
        }
    }

    #[test]
    fn should_show_a_history_entry_with_its_outcome_and_statistics() {
        let mut record = ExecutionRecord::start(
            ExecutionRecordId::from_uuid(Uuid::from_u128(5)),
            BackupPlanId::from_uuid(Uuid::from_u128(3)),
            Destination::LocalFolder {
                path: absolute_path("/mnt/nas"),
            },
            RunTrigger::UsbDrive,
            Timestamp::from_second(1_778_572_800).unwrap(),
            Some(ExecutionRecordId::from_uuid(Uuid::from_u128(4))),
        );
        let failed_files = vec![FailedFile {
            relative_path: RelativePath::new("home/anna/movie.mkv").unwrap(),
            problem: FileProblem::CannotStore(CannotStoreReason::SymbolicLinksNotSupported),
        }];
        let statistics = RunStatistics {
            change_counts: ChangeCounts {
                files_added: 1,
                files_changed: 2,
                files_deleted: 3,
                files_unchanged: 4,
            },
            bytes_copied: 500,
        };
        record
            .finish(
                RunOutcome::PartialFailure { failed_files },
                statistics,
                Timestamp::from_second(1_778_572_860).unwrap(),
            )
            .unwrap();

        assert_eq!(
            record.to_view(),
            HistoryEntryView {
                id: api_ids::ExecutionRecordId(Uuid::from_u128(5)),
                plan_id: api_ids::BackupPlanId(Uuid::from_u128(3)),
                destination: Some(DestinationView::LocalFolder {
                    path: path("/mnt/nas")
                }),
                trigger: TriggerView::UsbDrive,
                started_at: Timestamp::from_second(1_778_572_800).unwrap(),
                finished_at: Some(Timestamp::from_second(1_778_572_860).unwrap()),
                resumed_from: Some(api_ids::ExecutionRecordId(Uuid::from_u128(4))),
                outcome: Some(OutcomeView::PartialFailure {
                    failed_files: vec![FailedFileView {
                        relative_path: "home/anna/movie.mkv".to_string(),
                        problem: FileProblemView::CannotStore {
                            reason: CannotStoreReasonView::SymbolicLinksNotSupported
                        },
                    }]
                }),
                statistics: Some(StatisticsView {
                    files_added: 1,
                    files_changed: 2,
                    files_deleted: 3,
                    files_unchanged: 4,
                    bytes_copied: 500,
                }),
            }
        );
    }

    #[test]
    fn should_show_progress_with_whole_seconds_remaining() {
        let progress = Progress {
            files_completed: 3,
            total_files: 10,
            bytes_copied: 300,
            total_bytes: 1000,
            percent_complete: 30.0,
            estimated_time_remaining: Some(SignedDuration::from_secs(7)),
        };

        assert_eq!(
            progress.to_view(),
            ProgressView {
                files_completed: 3,
                total_files: 10,
                bytes_copied: 300,
                total_bytes: 1000,
                percent_complete: 30.0,
                estimated_time_remaining_in_seconds: Some(7),
            }
        );
    }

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
}
