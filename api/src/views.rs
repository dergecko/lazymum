//! Data shown to and entered by the user.

use std::path::PathBuf;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::ids::{BackupPlaceId, BackupPlanId, ExecutionRecordId};

/// Where a plan writes backups: a backup place and the folder inside it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DestinationView {
    /// The backup place.
    pub place_id: BackupPlaceId,
    /// Folder inside the place, `/`-separated. `None` means the place itself.
    pub subfolder: Option<String>,
}

/// Where the user wants a plan to back up to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DestinationChoiceView {
    /// A stored backup place, or a folder inside it.
    Place(DestinationView),
    /// A folder picked right now, saved as a backup place with the plan unless one has its path.
    NewFolder {
        /// The folder.
        path: PathBuf,
    },
}

/// A place backups are written to, like a folder or a registered USB drive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupPlaceView {
    /// The id plans refer to it by.
    pub id: BackupPlaceId,
    /// The name the user gave it.
    pub name: String,
    /// What kind of place it is.
    pub kind: PlaceKindView,
}

/// What kind of place a backup place is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaceKindView {
    /// A folder on a local disk or a mounted network share.
    Folder {
        /// The folder.
        path: PathBuf,
    },
    /// A USB drive, found wherever it is plugged in.
    UsbDrive,
}

/// A local time of day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeOfDayView {
    /// Hour from 0 to 23.
    pub hour: u8,
    /// Minute from 0 to 59.
    pub minute: u8,
}

/// A day of the week.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[allow(missing_docs, reason = "the weekday names explain themselves")]
pub enum WeekdayView {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

/// When a plan runs automatically.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScheduleView {
    /// Every day at the given local time.
    Daily {
        /// Local time of day to run at.
        time_of_day: TimeOfDayView,
    },
    /// On the selected weekdays at the given local time.
    Weekly {
        /// Days of the week to run on.
        weekdays: Vec<WeekdayView>,
        /// Local time of day to run at.
        time_of_day: TimeOfDayView,
    },
    /// Every N hours of real elapsed time.
    EveryNumberOfHours {
        /// Hours between two runs.
        hours: u8,
    },
}

/// Everything the user chooses for a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanSettingsView {
    /// The plan's name.
    pub name: String,
    /// The folders backed up.
    pub source_folders: Vec<PathBuf>,
    /// Where they are backed up to.
    pub destinations: Vec<DestinationView>,
    /// When it runs, how many versions it keeps, and what a plugged-in drive does.
    pub options: PlanOptionsView,
}

/// Versions a new plan keeps unless the user chooses otherwise.
pub const DEFAULT_VERSIONS_TO_KEEP: u8 = 3;

/// Most versions a plan may keep. The engine refuses more.
pub const MAXIMUM_VERSIONS_TO_KEEP: u8 = 50;

/// When a plan runs, how many versions it keeps, and what a plugged-in drive does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanOptionsView {
    /// When it runs automatically. `None` for manual and USB runs only.
    pub schedule: Option<ScheduleView>,
    /// How many versions are kept, at least 1.
    pub versions_to_keep: u8,
    /// What happens when one of its USB drives is plugged in.
    pub usb_trigger_mode: UsbTriggerModeView,
}

/// What a plan does when one of its USB drives is plugged in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UsbTriggerModeView {
    /// Back up to the drive at once.
    #[default]
    StartAtOnce,
    /// Show the plan as ready and wait for "Backup Now".
    AskFirst,
}

/// Everything the user chooses for a plan together with its folders and destinations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanChoicesView {
    /// The plan's name.
    pub name: String,
    /// The folders to back up.
    pub source_folders: Vec<PathBuf>,
    /// Where to back them up to.
    pub destinations: Vec<DestinationChoiceView>,
    /// When it runs, how many versions it keeps, and what a plugged-in drive does.
    pub options: PlanOptionsView,
}

/// A backup plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanView {
    /// The plan's id.
    pub id: BackupPlanId,
    /// The user's choices.
    pub settings: PlanSettingsView,
    /// Whether schedules and USB triggers start the plan.
    pub is_enabled: bool,
    /// When the schedule starts the plan next. A time that has passed means it starts now.
    pub next_scheduled_run_at: Option<Timestamp>,
    /// Another computer's newer backup this computer hasn't synced yet.
    pub waiting_sync: Option<WaitingSyncView>,
}

/// Another computer's backup newer than what this computer has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitingSyncView {
    /// The name of the computer that made it.
    pub computer_name: String,
    /// When it was made.
    pub backed_up_at: Timestamp,
}

/// A plan found in the backups on a place, which this computer can set up too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanOnPlaceView {
    /// The plan's id, the same on every computer.
    pub plan_id: BackupPlanId,
    /// The plan's name, if the backup tells it.
    pub plan_name: Option<String>,
    /// How many versions it keeps, if the backup tells it.
    pub versions_to_keep: Option<u8>,
    /// Its newest finished backup, `None` before the first one is done.
    pub newest_backup: Option<BackupOnPlaceView>,
    /// Whether this computer has the plan already.
    pub is_set_up_here: bool,
}

/// A finished backup found on a place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupOnPlaceView {
    /// When it was made.
    pub backed_up_at: Timestamp,
    /// The computer that made it, `None` if the backup doesn't tell.
    pub computer_name: Option<String>,
    /// The folders it holds, by the names they have on every computer.
    pub source_names: Vec<String>,
}

/// A folder of a plan set up from a backup: the name it has in the backups and where it is here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceView {
    /// The folder's name in the backups.
    pub name: String,
    /// The folder on this computer.
    pub folder: PathBuf,
}

/// What the user chooses for a plan found on a place, to set it up on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanAdoptionView {
    /// The plan's id from the backup.
    pub plan_id: BackupPlanId,
    /// The plan's name on this computer.
    pub name: String,
    /// Each folder of the backup with the folder it is on this computer.
    pub sources: Vec<SourceView>,
    /// Where to back up to, at least the place the plan was found on.
    pub destinations: Vec<DestinationChoiceView>,
    /// When it runs, how many versions it keeps, and what a plugged-in drive does.
    pub options: PlanOptionsView,
}

/// What started a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerView {
    /// The user clicked "Backup Now".
    Manual,
    /// The plan's schedule was due.
    Schedule,
    /// A registered USB drive was plugged in.
    UsbDrive,
    /// The user brought another computer's newest backup onto this one.
    Sync,
}

/// A file that could not be backed up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedFileView {
    /// The file inside the snapshot, `/`-separated.
    pub relative_path: String,
    /// What went wrong.
    pub problem: FileProblemView,
}

/// What went wrong with a single file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileProblemView {
    /// The operating system refused access, e.g. because the file is locked.
    PermissionDenied,
    /// The file disappeared while the run was working on it.
    NotFound,
    /// The destination ran out of space.
    NoSpaceLeft,
    /// Something unexpected already existed at the path.
    AlreadyExists,
    /// The destination can't store the file.
    CannotStore {
        /// Why.
        reason: CannotStoreReasonView,
    },
    /// An operating system error without a better category.
    Other {
        /// The operating system's message.
        message: String,
    },
}

/// Why a destination can't store a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CannotStoreReasonView {
    /// The file is larger than the destination allows.
    ExceedsMaximumFileSize {
        /// The destination's limit.
        maximum_file_size_in_bytes: u64,
    },
    /// The destination can't store symbolic links.
    SymbolicLinksNotSupported,
}

/// Why a run on a destination failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FailureView {
    /// The backup doesn't fit.
    InsufficientSpace {
        /// Bytes needed.
        required_bytes: u64,
        /// Bytes free.
        available_bytes: u64,
    },
    /// The destination was not available.
    DestinationUnreachable,
    /// The USB drive was unplugged during the run.
    DeviceRemoved,
    /// The destination lies inside a source folder.
    DestinationInsideSource {
        /// The destination folder.
        destination: PathBuf,
        /// The source folder containing it.
        source_folder: PathBuf,
    },
    /// A file system operation on the destination failed.
    FileSystem {
        /// The path the operation failed on.
        path: PathBuf,
        /// What went wrong.
        problem: FileProblemView,
    },
}

/// Why a run did not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkipReasonView {
    /// The plan was already running.
    AlreadyRunning,
    /// Another computer made a newer backup this computer hasn't synced yet.
    NewerBackupFromAnotherComputer,
}

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutcomeView {
    /// Every file was backed up.
    Success,
    /// The snapshot was completed without some files.
    PartialFailure {
        /// The files missing from the snapshot.
        failed_files: Vec<FailedFileView>,
    },
    /// No snapshot was completed.
    Failed {
        /// Why.
        reason: FailureView,
    },
    /// Nothing changed since the last backup, so no new snapshot was written.
    NothingChanged,
    /// The user stopped the run. The next run continues it.
    Stopped,
    /// The app was closed during the run. The next run continues it.
    Interrupted,
    /// The run never started.
    Skipped {
        /// Why.
        reason: SkipReasonView,
    },
}

/// File and byte counts of a run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatisticsView {
    /// Files not in the previous snapshot.
    pub files_added: u64,
    /// Files that differ from the previous snapshot.
    pub files_changed: u64,
    /// Files of the previous snapshot that no longer exist.
    pub files_deleted: u64,
    /// Files identical to the previous snapshot.
    pub files_unchanged: u64,
    /// Bytes copied by this attempt.
    pub bytes_copied: u64,
}

/// One entry of a plan's history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntryView {
    /// The entry's id.
    pub id: ExecutionRecordId,
    /// The plan that ran.
    pub plan_id: BackupPlanId,
    /// The destination written to. `None` for skipped runs.
    pub destination: Option<DestinationView>,
    /// What started the run.
    pub trigger: TriggerView,
    /// When the run started.
    pub started_at: Timestamp,
    /// When it ended. `None` while running.
    pub finished_at: Option<Timestamp>,
    /// The attempt whose unfinished snapshot this run continued.
    pub resumed_from: Option<ExecutionRecordId>,
    /// How it ended. `None` while running.
    pub outcome: Option<OutcomeView>,
    /// Whether the destination holds every current file afterwards.
    pub is_backed_up: bool,
    /// File and byte counts. `None` while running.
    pub statistics: Option<StatisticsView>,
    /// Whether the run left an unfinished snapshot that the next run continues.
    pub leaves_resumable_snapshot: bool,
    /// Whether the user threw away the unfinished snapshot this run left, so the next run starts over.
    pub is_unfinished_snapshot_discarded: bool,
    /// Files a sync replaced that had changed both here and on the other computer. Empty for backups.
    pub replaced_local_files: Vec<String>,
}

/// How a plan is doing, from the newest entry on each of its destinations.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanHealthView {
    /// No destination has an entry yet.
    #[default]
    NotBackedUpYet,
    /// A destination's newest entry has no outcome yet.
    Running,
    /// Every destination holds the current files.
    BackedUp,
    /// Some destinations hold the current files, or a run was partly successful, stopped or skipped.
    NeedsAttention {
        /// Destinations whose newest run backed up everything.
        backed_up_destinations: u32,
        /// Destinations with an entry.
        destinations: u32,
    },
    /// The newest run failed on every destination.
    Failed,
}

/// A language the window can be shown in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LanguageView {
    /// English.
    #[default]
    English,
    /// German.
    German,
}

/// What the user chose for lazymum itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferencesView {
    /// The chosen language. `None` follows the system's language.
    pub language: Option<LanguageView>,
    /// Whether the operating system starts lazymum at login. The system keeps this, not lazymum.
    pub starts_with_computer: bool,
}

/// What a drive can store, for warning before using it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DestinationCapabilitiesView {
    /// Unchanged files are hard linked, so versions take little space.
    pub supports_hard_links: bool,
    /// Symbolic links are kept as links.
    pub supports_symbolic_links: bool,
    /// Largest storable file, e.g. 4 GiB minus one byte on FAT32. `None` means no limit.
    pub maximum_file_size_in_bytes: Option<u64>,
}

/// A drive plugged in right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectedDriveView {
    /// Where its files are.
    pub mount_path: PathBuf,
    /// The name the operating system shows.
    pub volume_label: String,
    /// The registered drive it is, if it is one.
    pub registered: Option<BackupPlaceView>,
    /// What it can store, `None` when it can't be written to.
    pub capabilities: Option<DestinationCapabilitiesView>,
}

/// A backup place as the places screen shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupPlaceOverviewView {
    /// The place.
    pub place: BackupPlaceView,
    /// Names of the plans backing up into it, sorted.
    pub used_by: Vec<String>,
    /// Where it is right now: the folder, or where the drive is mounted. `None` when it isn't available.
    pub location: Option<PathBuf>,
    /// Free space where it is, `None` when it isn't available or unknown.
    pub free_space_in_bytes: Option<u64>,
    /// What it can store, `None` when it isn't available or can't be written to.
    pub capabilities: Option<DestinationCapabilitiesView>,
}

/// A plan's newest finished snapshot on one destination.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewestSnapshotView {
    /// The destination.
    pub destination: DestinationView,
    /// Whether the destination is available right now.
    pub is_reachable: bool,
    /// The snapshot's folder, `None` without a finished snapshot.
    pub snapshot_folder: Option<PathBuf>,
}

/// How far a run on one destination is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ProgressView {
    /// Files processed so far.
    pub files_completed: u64,
    /// Files in the snapshot.
    pub total_files: u64,
    /// Bytes copied so far.
    pub bytes_copied: u64,
    /// Bytes to copy in total.
    pub total_bytes: u64,
    /// Share of the work done, from 0 to 100.
    pub percent_complete: f64,
    /// Estimated seconds left. `None` until known.
    pub estimated_time_remaining_in_seconds: Option<u64>,
}
