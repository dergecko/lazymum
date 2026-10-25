//! The words the user reads. Engine messages carry no text, so translations only touch this module.

use api::messages::{EntityKind, RejectionReason};
use api::views::{
    CannotStoreReasonView, DestinationView, FailedFileView, FailureView, FileProblemView,
    OutcomeView, SkipReasonView, StatisticsView, TriggerView,
};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};

/// Appended to a plan's name to name the group of its folders.
pub const SOURCE_GROUP_SUFFIX: &str = " (folders)";

/// Appended to a plan's name to name the group of its backup locations.
pub const DESTINATION_GROUP_SUFFIX: &str = " (destinations)";

/// Turns an engine value into a sentence for the user.
pub trait Describe {
    /// The sentence.
    fn describe(&self) -> String;
}

impl Describe for OutcomeView {
    fn describe(&self) -> String {
        match self {
            Self::Success => "Backed up".to_string(),
            Self::PartialFailure { failed_files } => match failed_files.len() {
                1 => "Backed up, but 1 file couldn't be copied".to_string(),
                count => format!("Backed up, but {count} files couldn't be copied"),
            },
            Self::Failed { reason } => format!("Failed: {}", reason.describe()),
            Self::Stopped => "Stopped, continues where it left off next time".to_string(),
            Self::Interrupted => {
                "Interrupted because lazymum was closed, continues where it left off next time"
                    .to_string()
            }
            Self::Skipped {
                reason: SkipReasonView::AlreadyRunning,
            } => "Skipped, it was already running".to_string(),
        }
    }
}

impl Describe for FailureView {
    fn describe(&self) -> String {
        match self {
            Self::InsufficientSpace {
                required_bytes,
                available_bytes,
            } => format!(
                "not enough space. It needs {}, but only {} are free. Free up space or use a bigger drive",
                size(*required_bytes),
                size(*available_bytes)
            ),
            Self::DestinationUnreachable => {
                "the backup location isn't available. Check that the drive is plugged in or the network folder is connected".to_string()
            }
            Self::DeviceRemoved => {
                "the drive was unplugged. Plug it in again to continue the backup".to_string()
            }
            Self::DestinationInsideSource { destination, .. } => format!(
                "{} is inside a folder that is backed up. Choose a place outside the backed up folders",
                destination.display()
            ),
            Self::FileSystem { path, problem } => {
                format!("couldn't write {}, {}", path.display(), problem.describe())
            }
        }
    }
}

impl Describe for FileProblemView {
    fn describe(&self) -> String {
        match self {
            Self::PermissionDenied => {
                "lazymum isn't allowed to read or write it, or another program has it open"
                    .to_string()
            }
            Self::NotFound => "it no longer exists".to_string(),
            Self::NoSpaceLeft => "the drive is full".to_string(),
            Self::AlreadyExists => "something with the same name is in the way".to_string(),
            Self::CannotStore {
                reason:
                    CannotStoreReasonView::ExceedsMaximumFileSize {
                        maximum_file_size_in_bytes,
                    },
            } => format!(
                "it's too large for this drive, which stores at most {} per file",
                size(*maximum_file_size_in_bytes)
            ),
            Self::CannotStore {
                reason: CannotStoreReasonView::SymbolicLinksNotSupported,
            } => "it's a link, and this drive can't store links".to_string(),
            Self::Other { message } => format!("the system reported: {message}"),
        }
    }
}

impl Describe for RejectionReason {
    fn describe(&self) -> String {
        match self {
            Self::EmptyName => "Please enter a name.".to_string(),
            Self::NameTooLong { maximum_length } => {
                format!("The name can have at most {maximum_length} characters.")
            }
            Self::PathNotAbsolute { path } | Self::PathContainsParentComponent { path } => {
                format!("{} is not a valid folder.", path.display())
            }
            Self::InvalidSubfolder { subfolder } => {
                format!("{subfolder} is not a valid folder on the drive.")
            }
            Self::NoSourceFolders => "Please choose at least one folder to back up.".to_string(),
            Self::DuplicateSourceFolder { path } => format!("{} is chosen twice.", path.display()),
            Self::NestedSourceFolder { outer, inner } => format!(
                "{} is already backed up as part of {}.",
                inner.display(),
                outer.display()
            ),
            Self::NoDestinations => "Please choose where to back up to.".to_string(),
            Self::DuplicateDestination { .. } => "A destination is chosen twice.".to_string(),
            Self::NoWeekdaysSelected => "Please choose at least one weekday.".to_string(),
            Self::InvalidTimeOfDay { .. } => "Please enter a valid time.".to_string(),
            Self::ZeroHourInterval => {
                "Please choose at least one hour between backups.".to_string()
            }
            Self::ZeroVersionsToKeep => "Please keep at least one version.".to_string(),
            Self::NotFound { kind } => format!("The {} no longer exists.", kind.describe()),
            Self::StorageUnavailable { message } => format!(
                "lazymum can't open its settings right now. Close other lazymum windows and try again. (Details: {message})"
            ),
            Self::StorageCorrupt { message } => format!(
                "lazymum's settings file is damaged and can't be read. (Details: {message})"
            ),
            Self::NameTaken { name } => format!("The name {name} is already used."),
            Self::InUse { plan_names } => {
                format!("It is still used by {}.", plan_names.join(", "))
            }
            Self::DestinationInsideSource { destination, .. } => format!(
                "{} lies inside a folder that is backed up.",
                destination.display()
            ),
            Self::AlreadyRunning => "This backup is already running.".to_string(),
            Self::NotRunning => "This backup is not running.".to_string(),
            Self::DriveNotMounted { mount_path } => {
                format!(
                    "No drive is plugged in at {} anymore.",
                    mount_path.display()
                )
            }
            Self::DriveCannotBeMarked {
                mount_path,
                problem,
            } => format!(
                "The drive at {} can't be used for backups: {}.",
                mount_path.display(),
                problem.describe()
            ),
            Self::ZeroPageSize => "Nothing to show.".to_string(),
            Self::EngineStopped => "lazymum stopped working. Please restart it.".to_string(),
        }
    }
}

impl Describe for EntityKind {
    fn describe(&self) -> String {
        match self {
            Self::SourceGroup => "list of folders to back up",
            Self::DestinationGroup => "list of backup locations",
            Self::Plan => "backup plan",
        }
        .to_string()
    }
}

impl Describe for TriggerView {
    fn describe(&self) -> String {
        match self {
            Self::Manual => "Manual",
            Self::Schedule => "Schedule",
            Self::UsbDrive => "USB drive",
        }
        .to_string()
    }
}

impl Describe for DestinationView {
    fn describe(&self) -> String {
        match self {
            Self::LocalFolder { path } => path.display().to_string(),
            Self::UsbDrive {
                subfolder: Some(subfolder),
                ..
            } => format!("USB drive, {subfolder}"),
            Self::UsbDrive {
                subfolder: None, ..
            } => "USB drive".to_string(),
        }
    }
}

impl Describe for StatisticsView {
    fn describe(&self) -> String {
        let counts: Vec<String> = [
            (self.files_added, "new"),
            (self.files_changed, "changed"),
            (self.files_deleted, "deleted"),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, label)| format!("{count} {label}"))
        .collect();
        if counts.is_empty() {
            "no changes".to_string()
        } else {
            counts.join(", ")
        }
    }
}

/// Which files couldn't be copied and why, at most `limit` lines and a line counting the rest.
pub fn failed_files(failed_files: &[FailedFileView], limit: usize) -> String {
    let mut lines: Vec<String> = failed_files
        .iter()
        .take(limit)
        .map(|file| format!("{}: {}", file.relative_path, file.problem.describe()))
        .collect();
    let rest = failed_files.len().saturating_sub(limit);
    match rest {
        0 => {}
        1 => lines.push("and 1 more file".to_string()),
        rest => lines.push(format!("and {rest} more files")),
    }
    lines.join("\n")
}

/// A byte count in the largest fitting unit, e.g. `1.5 GB`.
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} bytes")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// A rough duration like `about 3 minutes`, for estimated times.
pub fn remaining(seconds: u64) -> String {
    match seconds {
        0..60 => "less than a minute".to_string(),
        60..3600 => format!("about {} minutes", seconds.div_ceil(60)),
        _ => format!("about {} hours", seconds.div_ceil(3600)),
    }
}

/// How long something took, e.g. `12 s`, `4 min` or `1 h 5 min`.
pub fn duration(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("{} min", seconds / 60),
        _ => format!("{} h {} min", seconds / 3600, seconds % 3600 / 60),
    }
}

/// A point in time near now in the user's time zone, e.g. `Today 14:02` or `2026-05-12 10:03`.
pub fn day_and_time(timestamp: Timestamp, now: Timestamp) -> String {
    day_and_time_in(timestamp, now, &TimeZone::system())
}

fn day_and_time_in(timestamp: Timestamp, now: Timestamp, time_zone: &TimeZone) -> String {
    let zoned = timestamp.to_zoned(time_zone.clone());
    let today = now.to_zoned(time_zone.clone()).date();
    let time = zoned.strftime("%H:%M");
    let is_days_away = |days: i64| {
        today
            .checked_add(days.days())
            .is_ok_and(|date| zoned.date() == date)
    };
    if is_days_away(0) {
        format!("Today {time}")
    } else if is_days_away(-1) {
        format!("Yesterday {time}")
    } else if is_days_away(1) {
        format!("Tomorrow {time}")
    } else {
        zoned.strftime("%Y-%m-%d %H:%M").to_string()
    }
}

/// A point in time in the user's time zone, e.g. `2026-05-12 10:03`.
pub fn moment(timestamp: Timestamp) -> String {
    timestamp
        .to_zoned(TimeZone::system())
        .strftime("%Y-%m-%d %H:%M")
        .to_string()
}

#[cfg(test)]
mod tests {
    use test_case::test_case;

    use super::*;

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
        assert_eq!(duration(seconds), expected);
    }

    #[test_case("2026-05-12T14:02:00Z", "Today 14:02" ; "today")]
    #[test_case("2026-05-11T20:00:00Z", "Yesterday 20:00" ; "yesterday")]
    #[test_case("2026-05-13T08:00:00Z", "Tomorrow 08:00" ; "tomorrow")]
    #[test_case("2026-05-10T09:30:00Z", "2026-05-10 09:30" ; "older days with their date")]
    fn should_name_today_yesterday_and_tomorrow(timestamp: &str, expected: &str) {
        let now: Timestamp = "2026-05-12T18:00:00Z".parse().unwrap();

        let text = day_and_time_in(timestamp.parse().unwrap(), now, &TimeZone::UTC);

        assert_eq!(text, expected);
    }

    #[test_case(statistics(12, 3, 0), "12 new, 3 changed" ; "only counts above zero")]
    #[test_case(statistics(0, 0, 1), "1 deleted" ; "deleted files")]
    #[test_case(statistics(0, 0, 0), "no changes" ; "nothing changed")]
    fn should_list_only_the_files_that_changed(statistics: StatisticsView, expected: &str) {
        assert_eq!(statistics.describe(), expected);
    }

    #[test]
    fn should_show_sizes_in_the_largest_fitting_unit() {
        assert_eq!(size(512), "512 bytes");
        assert_eq!(size(1_500_000_000), "1.5 GB");
    }

    #[test]
    fn should_round_remaining_time_up_to_whole_minutes_or_hours() {
        assert_eq!(remaining(42), "less than a minute");
        assert_eq!(remaining(61), "about 2 minutes");
        assert_eq!(remaining(3601), "about 2 hours");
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
            outcome.describe(),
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

        assert_eq!(outcome.describe(), expected);
    }

    #[test]
    fn should_say_how_large_files_on_the_drive_can_be() {
        let problem = FileProblemView::CannotStore {
            reason: CannotStoreReasonView::ExceedsMaximumFileSize {
                maximum_file_size_in_bytes: 4_294_967_295,
            },
        };

        assert_eq!(
            problem.describe(),
            "it's too large for this drive, which stores at most 4.3 GB per file"
        );
    }

    #[test]
    fn should_list_failed_files_up_to_a_limit() {
        let files: Vec<FailedFileView> = ["mail.pst", "a.txt", "b.txt", "c.txt"]
            .into_iter()
            .map(failed_file)
            .collect();

        let text = failed_files(&files, 2);

        let reason = "lazymum isn't allowed to read or write it, or another program has it open";
        assert_eq!(
            text,
            format!("home/anna/mail.pst: {reason}\nhome/anna/a.txt: {reason}\nand 2 more files")
        );
    }
}
