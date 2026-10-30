//! Turning engine values into sentences, in the language of the given [`Localization`].

use api::messages::{EntityKind, RejectionReason};
use api::views::{
    BackupPlaceView, CannotStoreReasonView, DestinationView, FailedFileView, FailureView,
    FileProblemView, HistoryEntryView, OutcomeView, ScheduleView, SkipReasonView, StatisticsView,
    TimeOfDayView, TriggerView, WeekdayView,
};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};

use crate::localization::Localization;

/// Turns an engine value into a sentence for the user.
pub trait Describe {
    /// The sentence in the localization's language.
    fn describe(&self, localization: &Localization) -> String;
}

impl Describe for OutcomeView {
    fn describe(&self, localization: &Localization) -> String {
        match self {
            Self::Success => localization.text("outcome-success"),
            Self::PartialFailure { failed_files } => localization.text_with(
                "outcome-partial-failure",
                &[("count", failed_files.len().into())],
            ),
            Self::Failed { reason } => localization.text_with(
                "outcome-failed",
                &[("reason", reason.describe(localization).into())],
            ),
            Self::NothingChanged => localization.text("outcome-nothing-changed"),
            Self::Stopped => localization.text("outcome-stopped"),
            Self::Interrupted => localization.text("outcome-interrupted"),
            Self::Skipped {
                reason: SkipReasonView::AlreadyRunning,
            } => localization.text("outcome-skipped-already-running"),
            Self::Skipped {
                reason: SkipReasonView::NewerBackupFromAnotherComputer,
            } => localization.text("outcome-skipped-sync-first"),
        }
    }
}

impl Describe for HistoryEntryView {
    fn describe(&self, localization: &Localization) -> String {
        let Some(outcome) = &self.outcome else {
            return localization.text("plan-running");
        };
        let started_over = match outcome {
            OutcomeView::Stopped => "outcome-stopped-started-over",
            OutcomeView::Interrupted => "outcome-interrupted-started-over",
            OutcomeView::Failed {
                reason: FailureView::DeviceRemoved,
            } => "outcome-device-removed-started-over",
            _ => return outcome.describe(localization),
        };
        if self.is_unfinished_snapshot_discarded {
            localization.text(started_over)
        } else {
            outcome.describe(localization)
        }
    }
}

impl Describe for FailureView {
    fn describe(&self, localization: &Localization) -> String {
        match self {
            Self::InsufficientSpace {
                required_bytes,
                available_bytes,
            } => localization.text_with(
                "failure-insufficient-space",
                &[
                    ("required", size(*required_bytes, localization).into()),
                    ("available", size(*available_bytes, localization).into()),
                ],
            ),
            Self::DestinationUnreachable => localization.text("failure-destination-unreachable"),
            Self::DeviceRemoved => localization.text("failure-device-removed"),
            Self::DestinationInsideSource { destination, .. } => localization.text_with(
                "failure-destination-inside-source",
                &[("destination", destination.display().to_string().into())],
            ),
            Self::FileSystem { path, problem } => localization.text_with(
                "failure-file-system",
                &[
                    ("path", path.display().to_string().into()),
                    ("problem", problem.describe(localization).into()),
                ],
            ),
        }
    }
}

impl Describe for FileProblemView {
    fn describe(&self, localization: &Localization) -> String {
        match self {
            Self::PermissionDenied => localization.text("problem-permission-denied"),
            Self::NotFound => localization.text("problem-not-found"),
            Self::NoSpaceLeft => localization.text("problem-no-space-left"),
            Self::AlreadyExists => localization.text("problem-already-exists"),
            Self::CannotStore {
                reason:
                    CannotStoreReasonView::ExceedsMaximumFileSize {
                        maximum_file_size_in_bytes,
                    },
            } => localization.text_with(
                "problem-too-large",
                &[(
                    "maximum",
                    size(*maximum_file_size_in_bytes, localization).into(),
                )],
            ),
            Self::CannotStore {
                reason: CannotStoreReasonView::SymbolicLinksNotSupported,
            } => localization.text("problem-symbolic-links-not-supported"),
            Self::Other { message } => {
                localization.text_with("problem-other", &[("message", message.clone().into())])
            }
        }
    }
}

impl Describe for RejectionReason {
    fn describe(&self, localization: &Localization) -> String {
        let with_path = |key: &str, path: &std::path::Path| {
            localization.text_with(key, &[("path", path.display().to_string().into())])
        };
        match self {
            Self::EmptyName => localization.text("rejection-empty-name"),
            Self::NameTooLong { maximum_length } => localization.text_with(
                "rejection-name-too-long",
                &[("maximum", (*maximum_length).into())],
            ),
            Self::PathNotAbsolute { path } | Self::PathContainsParentComponent { path } => {
                with_path("rejection-invalid-folder", path)
            }
            Self::InvalidSubfolder { subfolder } => localization.text_with(
                "rejection-invalid-subfolder",
                &[("subfolder", subfolder.clone().into())],
            ),
            Self::NoSourceFolders => localization.text("rejection-no-source-folders"),
            Self::DuplicateSourceFolder { path } => {
                with_path("rejection-duplicate-source-folder", path)
            }
            Self::InvalidSourceName { name } => localization.text_with(
                "rejection-invalid-source-name",
                &[("name", name.clone().into())],
            ),
            Self::DuplicateSourceName { name } => localization.text_with(
                "rejection-duplicate-source-name",
                &[("name", name.clone().into())],
            ),
            Self::NestedSourceFolder { outer, inner } => localization.text_with(
                "rejection-nested-source-folder",
                &[
                    ("inner", inner.display().to_string().into()),
                    ("outer", outer.display().to_string().into()),
                ],
            ),
            Self::NoDestinations => localization.text("rejection-no-destinations"),
            Self::DuplicateDestination { .. } => {
                localization.text("rejection-duplicate-destination")
            }
            Self::NoWeekdaysSelected => localization.text("rejection-no-weekdays"),
            Self::InvalidTimeOfDay { .. } => localization.text("rejection-invalid-time"),
            Self::ZeroHourInterval => localization.text("rejection-zero-hours"),
            Self::VersionsToKeepOutOfRange { maximum } => localization.text_with(
                "rejection-versions-out-of-range",
                &[("maximum", (*maximum).into())],
            ),
            Self::NotFound { kind } => localization.text_with(
                "rejection-not-found",
                &[("kind", kind.describe(localization).into())],
            ),
            Self::StorageUnavailable { message } => localization.text_with(
                "rejection-storage-unavailable",
                &[("message", message.clone().into())],
            ),
            Self::StorageCorrupt { message } => localization.text_with(
                "rejection-storage-corrupt",
                &[("message", message.clone().into())],
            ),
            Self::NameTaken { name } => {
                localization.text_with("rejection-name-taken", &[("name", name.clone().into())])
            }
            Self::PlanAlreadySetUp => localization.text("rejection-plan-already-set-up"),
            Self::InUse { plan_names } => localization.text_with(
                "rejection-in-use",
                &[("plans", plan_names.join(", ").into())],
            ),
            Self::DestinationInsideSource { destination, .. } => localization.text_with(
                "rejection-destination-inside-source",
                &[("destination", destination.display().to_string().into())],
            ),
            Self::FolderAlreadySaved { path } => localization.text_with(
                "rejection-folder-already-saved",
                &[("path", path.display().to_string().into())],
            ),
            Self::NotAFolder => localization.text("rejection-not-a-folder"),
            Self::AlreadyRunning => localization.text("rejection-already-running"),
            Self::SyncWaiting { waiting_sync } => localization.text_with(
                "rejection-sync-waiting",
                &[("computer", waiting_sync.computer_name.clone().into())],
            ),
            Self::NotRunning => localization.text("rejection-not-running"),
            Self::DriveNotMounted { mount_path } => {
                with_path("rejection-drive-not-mounted", mount_path)
            }
            Self::DriveCannotBeMarked {
                mount_path,
                problem,
            } => localization.text_with(
                "rejection-drive-cannot-be-marked",
                &[
                    ("path", mount_path.display().to_string().into()),
                    ("problem", problem.describe(localization).into()),
                ],
            ),
            Self::AutostartFailed { message } => localization.text_with(
                "rejection-autostart-failed",
                &[("message", message.clone().into())],
            ),
            Self::ZeroPageSize => localization.text("rejection-zero-page-size"),
            Self::EngineStopped => localization.text("rejection-engine-stopped"),
        }
    }
}

impl Describe for EntityKind {
    fn describe(&self, localization: &Localization) -> String {
        localization.text(match self {
            Self::BackupPlace => "entity-backup-place",
            Self::Plan => "entity-plan",
        })
    }
}

impl Describe for TriggerView {
    fn describe(&self, localization: &Localization) -> String {
        localization.text(match self {
            Self::Manual => "trigger-manual",
            Self::Schedule => "trigger-schedule",
            Self::UsbDrive => "trigger-usb-drive",
            Self::Sync => "trigger-sync",
        })
    }
}

/// A destination by the name of its place, e.g. `NAS` or `Blue stick, folder Photos`.
pub fn describe_destination(
    destination: &DestinationView,
    places: &[BackupPlaceView],
    localization: &Localization,
) -> String {
    let place = places
        .iter()
        .find(|place| place.id == destination.place_id)
        .map_or_else(
            || localization.text("destination-unknown-place"),
            |place| place.name.clone(),
        );
    match &destination.subfolder {
        Some(subfolder) => localization.text_with(
            "destination-in-place",
            &[
                ("place", place.into()),
                ("subfolder", subfolder.clone().into()),
            ],
        ),
        None => place,
    }
}

impl Describe for StatisticsView {
    fn describe(&self, localization: &Localization) -> String {
        let counts: Vec<String> = [
            (self.files_added, "statistics-new"),
            (self.files_changed, "statistics-changed"),
            (self.files_deleted, "statistics-deleted"),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, key)| localization.text_with(key, &[("count", count.into())]))
        .collect();
        if counts.is_empty() {
            localization.text("statistics-no-changes")
        } else {
            counts.join(", ")
        }
    }
}

/// Which files couldn't be copied and why, at most `limit` lines and a line counting the rest.
pub fn failed_files(
    failed_files: &[FailedFileView],
    limit: usize,
    localization: &Localization,
) -> String {
    let mut lines: Vec<String> = failed_files
        .iter()
        .take(limit)
        .map(|file| {
            format!(
                "{}: {}",
                file.relative_path,
                file.problem.describe(localization)
            )
        })
        .collect();
    let rest = failed_files.len().saturating_sub(limit);
    if rest > 0 {
        lines.push(localization.text_with("failed-files-more", &[("count", rest.into())]));
    }
    lines.join("\n")
}

/// The files a sync replaced, at most `limit` lines and a line counting the rest.
pub fn replaced_files(paths: &[String], limit: usize, localization: &Localization) -> String {
    let mut lines: Vec<String> = paths.iter().take(limit).cloned().collect();
    let rest = paths.len().saturating_sub(limit);
    if rest > 0 {
        lines.push(localization.text_with("failed-files-more", &[("count", rest.into())]));
    }
    lines.join("\n")
}

/// A byte count in the largest fitting unit, e.g. `1.5 GB`.
pub fn size(bytes: u64, localization: &Localization) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return localization.text_with("size-bytes", &[("count", bytes.into())]);
    }
    let mut value = bytes as f64 / 1000.0;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    let number = format!("{value:.1}").replace('.', &localization.text("decimal-separator"));
    format!("{number} {}", UNITS[unit])
}

/// A rough duration like `about 3 minutes`, for estimated times.
pub fn remaining(seconds: u64, localization: &Localization) -> String {
    match seconds {
        0..60 => localization.text("remaining-under-a-minute"),
        60..3600 => localization.text_with(
            "remaining-minutes",
            &[("count", seconds.div_ceil(60).into())],
        ),
        _ => localization.text_with(
            "remaining-hours",
            &[("count", seconds.div_ceil(3600).into())],
        ),
    }
}

/// How long something took, e.g. `12 s`, `4 min` or `1 h 5 min`.
pub fn duration(seconds: u64, localization: &Localization) -> String {
    match seconds {
        0..60 => localization.text_with("duration-seconds", &[("seconds", seconds.into())]),
        60..3600 => {
            localization.text_with("duration-minutes", &[("minutes", (seconds / 60).into())])
        }
        _ => localization.text_with(
            "duration-hours",
            &[
                ("hours", (seconds / 3600).into()),
                ("minutes", (seconds % 3600 / 60).into()),
            ],
        ),
    }
}

/// The weekdays in the order of the week, with the keys of their abbreviations.
pub const WEEKDAYS: [(WeekdayView, &str); 7] = [
    (WeekdayView::Monday, "weekday-monday"),
    (WeekdayView::Tuesday, "weekday-tuesday"),
    (WeekdayView::Wednesday, "weekday-wednesday"),
    (WeekdayView::Thursday, "weekday-thursday"),
    (WeekdayView::Friday, "weekday-friday"),
    (WeekdayView::Saturday, "weekday-saturday"),
    (WeekdayView::Sunday, "weekday-sunday"),
];

/// When a plan runs, e.g. `Every day at 18:00`. `None` is a plan that only runs when started.
pub fn describe_schedule(schedule: Option<&ScheduleView>, localization: &Localization) -> String {
    match schedule {
        None => localization.text("schedule-manual"),
        Some(ScheduleView::Daily { time_of_day }) => {
            localization.text_with("schedule-daily", &[("time", clock(*time_of_day).into())])
        }
        Some(ScheduleView::Weekly {
            weekdays,
            time_of_day,
        }) => {
            let days: Vec<String> = WEEKDAYS
                .iter()
                .filter(|(weekday, _)| weekdays.contains(weekday))
                .map(|(_, key)| localization.text(key))
                .collect();
            localization.text_with(
                "schedule-weekly",
                &[
                    ("days", days.join(", ").into()),
                    ("time", clock(*time_of_day).into()),
                ],
            )
        }
        Some(ScheduleView::EveryNumberOfHours { hours }) => {
            localization.text_with("schedule-hours", &[("hours", (*hours).into())])
        }
    }
}

fn clock(time_of_day: TimeOfDayView) -> String {
    format!("{:02}:{:02}", time_of_day.hour, time_of_day.minute)
}

/// A point in time near now in the user's time zone, e.g. `Today 14:02` or `2026-05-12 10:03`.
pub fn day_and_time(timestamp: Timestamp, now: Timestamp, localization: &Localization) -> String {
    day_and_time_in(timestamp, now, &TimeZone::system(), localization)
}

fn day_and_time_in(
    timestamp: Timestamp,
    now: Timestamp,
    time_zone: &TimeZone,
    localization: &Localization,
) -> String {
    let zoned = timestamp.to_zoned(time_zone.clone());
    let today = now.to_zoned(time_zone.clone()).date();
    let time = zoned.strftime("%H:%M").to_string();
    let is_days_away = |days: i64| {
        today
            .checked_add(days.days())
            .is_ok_and(|date| zoned.date() == date)
    };
    let key = if is_days_away(0) {
        "day-today"
    } else if is_days_away(-1) {
        "day-yesterday"
    } else if is_days_away(1) {
        "day-tomorrow"
    } else {
        return moment_in(timestamp, time_zone, localization);
    };
    localization.text_with(key, &[("time", time.into())])
}

/// A point in time in the user's time zone, e.g. `2026-05-12 10:03`.
pub fn moment(timestamp: Timestamp, localization: &Localization) -> String {
    moment_in(timestamp, &TimeZone::system(), localization)
}

fn moment_in(timestamp: Timestamp, time_zone: &TimeZone, localization: &Localization) -> String {
    timestamp
        .to_zoned(time_zone.clone())
        .strftime(&localization.text("date-and-time-format"))
        .to_string()
}

#[cfg(test)]
mod tests {
    use test_case::test_case;

    use super::*;

    fn english() -> Localization {
        Localization::default()
    }

    fn statistics(files_added: u64, files_changed: u64, files_deleted: u64) -> StatisticsView {
        StatisticsView {
            files_added,
            files_changed,
            files_deleted,
            files_unchanged: 100,
            bytes_copied: 0,
        }
    }

    #[test_case(12, "12 s" ; "seconds under a minute")]
    #[test_case(245, "4 min" ; "whole minutes under an hour")]
    #[test_case(3_930, "1 h 5 min" ; "hours and minutes")]
    fn should_show_durations_in_whole_units(seconds: u64, expected: &str) {
        assert_eq!(duration(seconds, &english()), expected);
    }

    #[test_case("2026-05-12T14:02:00Z", "Today 14:02" ; "today")]
    #[test_case("2026-05-11T20:00:00Z", "Yesterday 20:00" ; "yesterday")]
    #[test_case("2026-05-13T08:00:00Z", "Tomorrow 08:00" ; "tomorrow")]
    #[test_case("2026-05-10T09:30:00Z", "2026-05-10 09:30" ; "older days with their date")]
    fn should_name_today_yesterday_and_tomorrow(timestamp: &str, expected: &str) {
        let now: Timestamp = "2026-05-12T18:00:00Z".parse().unwrap();

        let text = day_and_time_in(timestamp.parse().unwrap(), now, &TimeZone::UTC, &english());

        assert_eq!(text, expected);
    }

    #[test_case(statistics(12, 3, 0), "12 new, 3 changed" ; "only counts above zero")]
    #[test_case(statistics(0, 0, 1), "1 deleted" ; "deleted files")]
    #[test_case(statistics(0, 0, 0), "no changes" ; "nothing changed")]
    fn should_list_only_the_files_that_changed(statistics: StatisticsView, expected: &str) {
        assert_eq!(statistics.describe(&english()), expected);
    }

    #[test]
    fn should_write_sizes_and_dates_the_way_the_language_does() {
        let german = Localization::new(api::views::LanguageView::German);
        let moment: Timestamp = "2026-05-10T09:30:00Z".parse().unwrap();

        assert_eq!(size(1_500_000_000, &german), "1,5 GB");
        assert_eq!(
            moment_in(moment, &TimeZone::UTC, &german),
            "10.05.2026 09:30"
        );
    }

    #[test]
    fn should_show_sizes_in_the_largest_fitting_unit() {
        assert_eq!(size(512, &english()), "512 bytes");
        assert_eq!(size(1_500_000_000, &english()), "1.5 GB");
    }

    #[test_case(42, "less than a minute" ; "under a minute")]
    #[test_case(60, "about 1 minute" ; "one minute")]
    #[test_case(61, "about 2 minutes" ; "rounded up to whole minutes")]
    #[test_case(3601, "about 2 hours" ; "rounded up to whole hours")]
    fn should_round_remaining_time_up_to_whole_minutes_or_hours(seconds: u64, expected: &str) {
        assert_eq!(remaining(seconds, &english()), expected);
    }

    #[test]
    fn should_describe_a_full_destination_with_both_sizes() {
        let outcome = OutcomeView::Failed {
            reason: FailureView::InsufficientSpace {
                required_bytes: 120_000_000_000,
                available_bytes: 80_000_000_000,
            },
        };

        assert_eq!(
            outcome.describe(&english()),
            "Failed: not enough space. It needs 120.0 GB, but only 80.0 GB are free. Free up space or use a bigger drive"
        );
    }

    fn failed_file(name: &str) -> FailedFileView {
        FailedFileView {
            relative_path: format!("home/anna/{name}"),
            problem: FileProblemView::PermissionDenied,
        }
    }

    #[test_case(1, "Backed up, but 1 file couldn't be copied" ; "one file")]
    #[test_case(3, "Backed up, but 3 files couldn't be copied" ; "several files")]
    fn should_count_the_files_that_could_not_be_copied(count: usize, expected: &str) {
        let outcome = OutcomeView::PartialFailure {
            failed_files: (0..count)
                .map(|number| failed_file(&format!("{number}.txt")))
                .collect(),
        };

        assert_eq!(outcome.describe(&english()), expected);
    }

    fn entry(outcome: OutcomeView, is_unfinished_snapshot_discarded: bool) -> HistoryEntryView {
        HistoryEntryView {
            id: api::ids::ExecutionRecordId(uuid::Uuid::nil()),
            plan_id: api::ids::BackupPlanId(uuid::Uuid::nil()),
            destination: None,
            trigger: TriggerView::Manual,
            started_at: Timestamp::UNIX_EPOCH,
            finished_at: Some(Timestamp::UNIX_EPOCH),
            resumed_from: None,
            outcome: Some(outcome),
            is_backed_up: false,
            statistics: None,
            leaves_resumable_snapshot: !is_unfinished_snapshot_discarded,
            is_unfinished_snapshot_discarded,
            replaced_local_files: Vec::new(),
        }
    }

    #[test_case(entry(OutcomeView::NothingChanged, false), "Nothing changed since the last backup" ; "nothing changed")]
    #[test_case(entry(OutcomeView::Stopped, false), "Stopped, continues where it left off next time" ; "stopped")]
    #[test_case(entry(OutcomeView::Stopped, true), "Stopped, the next backup starts over" ; "stopped and started over")]
    #[test_case(entry(OutcomeView::Interrupted, true), "Interrupted because lazymum was closed, the next backup starts over" ; "interrupted and started over")]
    fn should_say_when_the_next_backup_starts_over(entry: HistoryEntryView, expected: &str) {
        assert_eq!(entry.describe(&english()), expected);
    }

    #[test]
    fn should_say_how_large_files_on_the_drive_can_be() {
        let problem = FileProblemView::CannotStore {
            reason: CannotStoreReasonView::ExceedsMaximumFileSize {
                maximum_file_size_in_bytes: 4_294_967_295,
            },
        };

        assert_eq!(
            problem.describe(&english()),
            "it's too large for this drive, which stores at most 4.3 GB per file"
        );
    }

    #[test]
    fn should_list_failed_files_up_to_a_limit() {
        let files: Vec<FailedFileView> = ["mail.pst", "a.txt", "b.txt", "c.txt"]
            .into_iter()
            .map(failed_file)
            .collect();

        let text = failed_files(&files, 2, &english());

        let reason = "lazymum isn't allowed to read or write it, or another program has it open";
        assert_eq!(
            text,
            format!("home/anna/mail.pst: {reason}\nhome/anna/a.txt: {reason}\nand 2 more files")
        );
    }

    fn at_six_pm() -> TimeOfDayView {
        TimeOfDayView {
            hour: 18,
            minute: 5,
        }
    }

    #[test_case(None, "Only manually" ; "manual")]
    #[test_case(Some(ScheduleView::Daily { time_of_day: at_six_pm() }), "Every day at 18:05" ; "daily")]
    #[test_case(Some(ScheduleView::Weekly { weekdays: vec![WeekdayView::Friday, WeekdayView::Monday], time_of_day: at_six_pm() }), "Mo, Fr at 18:05" ; "weekly in the order of the week")]
    #[test_case(Some(ScheduleView::EveryNumberOfHours { hours: 1 }), "Every hour" ; "every hour")]
    #[test_case(Some(ScheduleView::EveryNumberOfHours { hours: 6 }), "Every 6 hours" ; "every few hours")]
    fn should_describe_when_a_plan_runs(schedule: Option<ScheduleView>, expected: &str) {
        assert_eq!(describe_schedule(schedule.as_ref(), &english()), expected);
    }

    fn places() -> Vec<BackupPlaceView> {
        vec![BackupPlaceView {
            id: api::ids::BackupPlaceId(uuid::Uuid::from_u128(7)),
            name: "Blue stick".to_string(),
            kind: api::views::PlaceKindView::UsbDrive,
        }]
    }

    #[test_case(7, None, "Blue stick" ; "a place by its name")]
    #[test_case(7, Some("Photos"), "Blue stick, folder Photos" ; "a folder inside a place")]
    #[test_case(8, None, "a removed backup place" ; "a place that is gone")]
    fn should_describe_a_destination_by_its_place(
        place: u128,
        subfolder: Option<&str>,
        expected: &str,
    ) {
        let destination = DestinationView {
            place_id: api::ids::BackupPlaceId(uuid::Uuid::from_u128(place)),
            subfolder: subfolder.map(str::to_string),
        };

        assert_eq!(
            describe_destination(&destination, &places(), &english()),
            expected
        );
    }
}
