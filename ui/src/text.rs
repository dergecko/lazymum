//! The words the user reads. Engine messages carry no text, so translations only touch this module.

use api::messages::{EntityKind, RejectionReason};
use api::views::{FailureView, FileProblemView, OutcomeView, SkipReasonView};
use jiff::Timestamp;
use jiff::tz::TimeZone;

/// Turns an engine value into a sentence for the user.
pub trait Describe {
    /// The sentence.
    fn describe(&self) -> String;
}

impl Describe for OutcomeView {
    fn describe(&self) -> String {
        match self {
            Self::Success => "Backed up".to_string(),
            Self::PartialFailure { failed_files } => {
                format!(
                    "Backed up, {} files could not be copied",
                    failed_files.len()
                )
            }
            Self::Failed { reason } => format!("Failed: {}", reason.describe()),
            Self::Stopped => "Stopped, continues where it left off".to_string(),
            Self::Interrupted => "Interrupted, continues where it left off".to_string(),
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
                "not enough space, needs {}, {} free",
                size(*required_bytes),
                size(*available_bytes)
            ),
            Self::DestinationUnreachable => "the destination is not available".to_string(),
            Self::DeviceRemoved => "the drive was removed".to_string(),
            Self::DestinationInsideSource { destination, .. } => format!(
                "{} lies inside a folder that is backed up",
                destination.display()
            ),
            Self::FileSystem { path, problem } => {
                format!("{} at {}", problem.describe(), path.display())
            }
        }
    }
}

impl Describe for FileProblemView {
    fn describe(&self) -> String {
        match self {
            Self::PermissionDenied => "access denied".to_string(),
            Self::NotFound => "not found".to_string(),
            Self::NoSpaceLeft => "no space left".to_string(),
            Self::AlreadyExists => "already exists".to_string(),
            Self::CannotStore { .. } => "the destination can't store it".to_string(),
            Self::Other { message } => message.clone(),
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
            Self::StorageUnavailable { message } | Self::StorageCorrupt { message } => {
                format!("lazymum can't read its settings: {message}")
            }
            Self::ZeroPageSize => "Nothing to show.".to_string(),
            Self::EngineStopped => "lazymum stopped working. Please restart it.".to_string(),
        }
    }
}

impl Describe for EntityKind {
    fn describe(&self) -> String {
        match self {
            Self::SourceGroup => "folder group",
            Self::DestinationGroup => "destination group",
            Self::Plan => "backup plan",
        }
        .to_string()
    }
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

/// A point in time in the user's time zone, e.g. `2026-05-12 10:03`.
pub fn moment(timestamp: Timestamp) -> String {
    timestamp
        .to_zoned(TimeZone::system())
        .strftime("%Y-%m-%d %H:%M")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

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
            "Failed: not enough space, needs 120.0 GB, 80.0 GB free"
        );
    }
}
