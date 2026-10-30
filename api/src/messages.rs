//! Commands and queries sent to the engine, and the events it publishes.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::ids::{BackupPlaceId, BackupPlanId};
use crate::views::{
    BackupPlaceOverviewView, BackupPlaceView, ConnectedDriveView, DestinationView, FileProblemView,
    HistoryEntryView, NewestSnapshotView, PlanAdoptionView, PlanChoicesView, PlanHealthView,
    PlanOnPlaceView, PlanView, PreferencesView, ProgressView, WaitingSyncView,
};

/// A change the user asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Command {
    /// Creates a plan with its folders and destinations, or nothing when anything fails.
    CreatePlan {
        /// What the wizard collected.
        plan: PlanChoicesView,
    },
    /// Changes a plan with its folders and destinations, or nothing when anything fails.
    EditPlanChoices {
        /// The plan to change.
        id: BackupPlanId,
        /// Everything the user chose, replacing the plan's settings, folders and destinations.
        plan: PlanChoicesView,
    },
    /// Sets up a plan found on a place on this computer, under the plan's id.
    AdoptPlan {
        /// What the user chose.
        adoption: PlanAdoptionView,
    },
    /// Brings the newest backup another computer made onto the plan's folders.
    SyncPlanNow {
        /// The plan to sync.
        plan_id: BackupPlanId,
    },
    /// Deletes a plan, keeping its history.
    DeletePlan {
        /// The plan to delete.
        id: BackupPlanId,
    },
    /// Lets schedules and USB triggers start the plan, or stops them from doing so.
    SetPlanEnabled {
        /// The plan to change.
        id: BackupPlanId,
        /// Whether it is enabled.
        is_enabled: bool,
    },
    /// Runs a plan now, continuing an unfinished snapshot if there is one.
    RunPlanNow {
        /// The plan to run.
        plan_id: BackupPlanId,
        /// Back up although another computer's newer backup waits to be synced, as the user decided.
        even_if_sync_waits: bool,
    },
    /// Stops a running plan, keeping what it wrote for the next run.
    StopRun {
        /// The plan to stop.
        plan_id: BackupPlanId,
    },
    /// Deletes the plan's unfinished snapshots so the next run starts over.
    DiscardUnfinishedBackup {
        /// The plan to start over.
        plan_id: BackupPlanId,
    },
    /// Replaces the user's preferences.
    SetPreferences {
        /// The new preferences.
        preferences: PreferencesView,
    },
    /// Saves a folder as a backup place.
    AddFolderPlace {
        /// The name the user gives it.
        name: String,
        /// The folder.
        path: PathBuf,
    },
    /// Renames a backup place.
    RenamePlace {
        /// The place to rename.
        id: BackupPlaceId,
        /// The new name.
        name: String,
    },
    /// Points a folder place at another folder, the plans backing up there follow.
    MoveFolderPlace {
        /// The folder place to move.
        id: BackupPlaceId,
        /// The new folder.
        path: PathBuf,
    },
    /// Deletes a backup place no plan backs up to. The backups in it stay.
    DeletePlace {
        /// The place to delete.
        id: BackupPlaceId,
    },
    /// Marks the drive mounted at `mount_path` as a backup destination, or renames it if it is one.
    RegisterUsbDrive {
        /// Where the drive is mounted right now.
        mount_path: PathBuf,
        /// The name the user gives it.
        label: String,
    },
}

/// A command the engine carried out, with the id of anything it created.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandAccepted {
    /// The command was carried out and created nothing.
    Done,
    /// A plan was created.
    PlanCreated(BackupPlanId),
    /// A drive was registered.
    UsbDriveRegistered(BackupPlaceId),
    /// A folder was saved as a backup place.
    PlaceAdded(BackupPlaceId),
}

/// A command the engine refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandRejected {
    /// Why the command was refused.
    pub reason: RejectionReason,
}

/// The kinds of stored items a request can refer to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntityKind {
    /// A backup place, like a folder or a USB drive.
    BackupPlace,
    /// A backup plan.
    Plan,
}

/// Why the engine refused a request. The user interface turns it into text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RejectionReason {
    /// A name is empty or only whitespace.
    EmptyName,
    /// A name is longer than allowed.
    NameTooLong {
        /// Longest allowed name, in characters.
        maximum_length: u32,
    },
    /// A folder path is relative.
    PathNotAbsolute {
        /// The path as entered.
        path: PathBuf,
    },
    /// A folder path contains `..`.
    PathContainsParentComponent {
        /// The path as entered.
        path: PathBuf,
    },
    /// A folder on a USB drive is not a valid relative path.
    InvalidSubfolder {
        /// The subfolder as entered.
        subfolder: String,
    },
    /// A plan has no folders.
    NoSourceFolders,
    /// A folder is listed twice in a plan.
    DuplicateSourceFolder {
        /// The folder.
        path: PathBuf,
    },
    /// A folder name from a backup can't be used as a folder name.
    InvalidSourceName {
        /// The name.
        name: String,
    },
    /// Two sources of a plan would be stored under the same name in a snapshot.
    DuplicateSourceName {
        /// The name.
        name: String,
    },
    /// A source folder lies inside another one of the plan.
    NestedSourceFolder {
        /// The containing folder.
        outer: PathBuf,
        /// The folder inside it.
        inner: PathBuf,
    },
    /// A plan has no destinations.
    NoDestinations,
    /// A destination is listed twice in a plan.
    DuplicateDestination {
        /// The destination.
        destination: DestinationView,
    },
    /// A weekly schedule has no weekdays.
    NoWeekdaysSelected,
    /// A time of day is out of range.
    InvalidTimeOfDay {
        /// The hour as entered.
        hour: u8,
        /// The minute as entered.
        minute: u8,
    },
    /// An interval schedule has zero hours.
    ZeroHourInterval,
    /// A plan keeps no version or more than the maximum.
    VersionsToKeepOutOfRange {
        /// The most versions a plan may keep.
        maximum: u8,
    },
    /// The item doesn't exist.
    NotFound {
        /// What was looked for.
        kind: EntityKind,
    },
    /// Another item of the same kind already has the name.
    NameTaken {
        /// The name.
        name: String,
    },
    /// This computer has the plan already, so it can't be set up from a backup again.
    PlanAlreadySetUp,
    /// The place is used by plans and can't be deleted.
    InUse {
        /// Names of the plans using it.
        plan_names: Vec<String>,
    },
    /// A plan would write into one of its own source folders.
    DestinationInsideSource {
        /// The destination folder.
        destination: PathBuf,
        /// The source folder containing it.
        source_folder: PathBuf,
    },
    /// Another backup place is this folder already.
    FolderAlreadySaved {
        /// The folder.
        path: PathBuf,
    },
    /// Only a folder place can be moved to another folder, a drive is found wherever it is plugged in.
    NotAFolder,
    /// The plan is already running.
    AlreadyRunning,
    /// The plan is not running, so it can't be stopped.
    NotRunning,
    /// The storage could not be reached.
    StorageUnavailable {
        /// The storage's message.
        message: String,
    },
    /// Stored data could not be read.
    StorageCorrupt {
        /// The storage's message.
        message: String,
    },
    /// No drive is mounted at the path, e.g. because it was unplugged meanwhile.
    DriveNotMounted {
        /// Where the drive was expected.
        mount_path: PathBuf,
    },
    /// The drive's marker couldn't be written, e.g. because the drive is read only.
    DriveCannotBeMarked {
        /// Where the drive is mounted.
        mount_path: PathBuf,
        /// What went wrong.
        problem: FileProblemView,
    },
    /// The operating system refused to start lazymum at login, or to stop that.
    AutostartFailed {
        /// The system's message.
        message: String,
    },
    /// Another computer's newer backup waits to be synced, so backing up now would hide it.
    SyncWaiting {
        /// The backup that waits.
        waiting_sync: WaitingSyncView,
    },
    /// A history page was asked for with zero entries per page.
    ZeroPageSize,
    /// The engine is no longer running.
    EngineStopped,
}

/// A question to the engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Query {
    /// All plans.
    ListPlans,
    /// One page of a plan's history, newest first.
    GetHistory {
        /// The plan.
        plan_id: BackupPlanId,
        /// Which page, starting at 0.
        page_number: u32,
        /// Entries per page, at least 1.
        page_size: u32,
    },
    /// The newest history entry on each destination of a plan, in the plan's order.
    ///
    /// Destinations the plan never backed up to have none.
    GetLatestEntries {
        /// The plan.
        plan_id: BackupPlanId,
    },
    /// The plans backed up below a folder, such as a NAS folder or the root of a drive.
    ListPlansOnPlace {
        /// The folder that holds the `lazymum` folder.
        folder: PathBuf,
    },
    /// A plan's newest finished snapshot on each of its destinations.
    ListNewestSnapshots {
        /// The plan.
        plan_id: BackupPlanId,
    },
    /// The drives plugged in right now that could be backup destinations.
    ListConnectedDrives,
    /// All backup places, folders and drives plugged in or not, sorted by name.
    ListBackupPlaces,
    /// All backup places sorted by name, with their plans, where they are and their free space.
    GetBackupPlacesOverview,
    /// The user's preferences.
    GetPreferences,
}

/// The engine's answer to a [`Query`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum QueryResult {
    /// Answer to [`Query::ListPlans`].
    Plans(Vec<PlanView>),
    /// Answer to [`Query::GetHistory`].
    History(Vec<HistoryEntryView>),
    /// Answer to [`Query::GetLatestEntries`].
    LatestEntries {
        /// The newest entry on each destination that has one, in the plan's order.
        entries: Vec<HistoryEntryView>,
        /// How the plan is doing, judged from these entries.
        health: PlanHealthView,
    },
    /// Answer to [`Query::ListPlansOnPlace`].
    PlansOnPlace {
        /// The folder holding the `lazymum` folder, the one above the picked folder when that was `lazymum` itself.
        folder: PathBuf,
        /// The plans found there.
        plans: Vec<PlanOnPlaceView>,
    },
    /// Answer to [`Query::ListNewestSnapshots`].
    NewestSnapshots(Vec<NewestSnapshotView>),
    /// Answer to [`Query::ListConnectedDrives`].
    ConnectedDrives(Vec<ConnectedDriveView>),
    /// Answer to [`Query::ListBackupPlaces`].
    BackupPlaces(Vec<BackupPlaceView>),
    /// Answer to [`Query::GetBackupPlacesOverview`].
    BackupPlacesOverview(Vec<BackupPlaceOverviewView>),
    /// Answer to [`Query::GetPreferences`].
    Preferences(PreferencesView),
    /// The query could not be answered.
    Failed {
        /// Why.
        reason: RejectionReason,
    },
}

/// Something that happened in the engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Event {
    /// Plans or backup places changed.
    ConfigurationChanged,
    /// A plan started writing to a destination.
    RunStarted {
        /// The plan.
        plan_id: BackupPlanId,
        /// The destination.
        destination: DestinationView,
        /// Whether it continues an unfinished snapshot.
        is_resumed: bool,
    },
    /// Progress of a plan on a destination.
    BackupProgress {
        /// The plan.
        plan_id: BackupPlanId,
        /// The destination.
        destination: DestinationView,
        /// How far it is.
        progress: ProgressView,
    },
    /// A plan finished on a destination, with its history entry.
    DestinationFinished {
        /// The plan.
        plan_id: BackupPlanId,
        /// The finished history entry.
        entry: HistoryEntryView,
        /// How the plan is doing now.
        health: PlanHealthView,
    },
    /// A plan finished on all its destinations and can run again.
    RunFinished {
        /// The plan.
        plan_id: BackupPlanId,
    },
    /// A request to run a plan was refused.
    RunRejected {
        /// The plan.
        plan_id: BackupPlanId,
        /// Why.
        reason: RejectionReason,
    },
    /// A drive was plugged in that a plan asking first backs up to.
    PlanReady {
        /// The plan waiting for "Backup Now".
        plan_id: BackupPlanId,
        /// The drive.
        device_id: BackupPlaceId,
        /// The drive's name, e.g. "Blue stick".
        drive_label: String,
    },
    /// A registered drive was unplugged.
    DriveDisconnected {
        /// The drive.
        device_id: BackupPlaceId,
    },
    /// Drives were plugged in or unplugged, registered or not.
    DrivesChanged,
    /// A sync found nothing newer from another computer.
    AlreadyInSync {
        /// The plan.
        plan_id: BackupPlanId,
    },
    /// Another computer backed up the plan since it was last looked at, or the sync isn't waiting anymore.
    WaitingSyncChanged {
        /// The plan.
        plan_id: BackupPlanId,
        /// The backup that waits to be synced, if any.
        waiting_sync: Option<WaitingSyncView>,
    },
    /// A scheduled or drive-triggered run was skipped, with its history entry.
    RunSkipped {
        /// The plan.
        plan_id: BackupPlanId,
        /// The skipped run's history entry.
        entry: HistoryEntryView,
    },
    /// The user's preferences changed.
    PreferencesChanged {
        /// The new preferences.
        preferences: PreferencesView,
    },
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;

    use jiff::Timestamp;
    use serde::de::DeserializeOwned;
    use uuid::Uuid;

    use super::*;
    use crate::ids::{BackupPlaceId, ExecutionRecordId};
    use crate::views::PlanOptionsView;
    use crate::views::{
        BackupOnPlaceView, CannotStoreReasonView, DestinationCapabilitiesView,
        DestinationChoiceView, FailedFileView, FailureView, LanguageView, OutcomeView,
        PlaceKindView, ScheduleView, SourceView, StatisticsView, TimeOfDayView, TriggerView,
        UsbTriggerModeView, WeekdayView,
    };

    fn assert_round_trips<T>(message: T)
    where
        T: Serialize + DeserializeOwned + PartialEq + Debug,
    {
        let json = serde_json::to_string(&message).unwrap();
        let read_back: T = serde_json::from_str(&json).unwrap();
        assert_eq!(read_back, message, "read back from {json}");
    }

    fn plan_id() -> BackupPlanId {
        BackupPlanId(Uuid::from_u128(3))
    }

    #[test]
    fn should_round_trip_commands() {
        assert_round_trips(Command::StopRun { plan_id: plan_id() });
        assert_round_trips(Command::EditPlanChoices {
            id: plan_id(),
            plan: PlanChoicesView {
                name: "Photos".to_string(),
                source_folders: vec![PathBuf::from("/home/anna/photos")],
                destinations: vec![DestinationChoiceView::Place(DestinationView {
                    place_id: BackupPlaceId(Uuid::from_u128(4)),
                    subfolder: Some("Backups".to_string()),
                })],
                options: PlanOptionsView {
                    schedule: Some(ScheduleView::Weekly {
                        weekdays: vec![WeekdayView::Monday, WeekdayView::Friday],
                        time_of_day: TimeOfDayView {
                            hour: 8,
                            minute: 30,
                        },
                    }),
                    versions_to_keep: 2,
                    usb_trigger_mode: UsbTriggerModeView::AskFirst,
                },
            },
        });
        assert_round_trips(Command::CreatePlan {
            plan: PlanChoicesView {
                name: "Photos".to_string(),
                source_folders: vec![PathBuf::from("/home/anna/photos")],
                destinations: vec![DestinationChoiceView::NewFolder {
                    path: PathBuf::from("/mnt/nas"),
                }],
                options: PlanOptionsView {
                    schedule: Some(ScheduleView::EveryNumberOfHours { hours: 6 }),
                    versions_to_keep: 5,
                    usb_trigger_mode: UsbTriggerModeView::StartAtOnce,
                },
            },
        });
    }

    #[test]
    fn should_round_trip_drive_messages() {
        let stick = BackupPlaceView {
            id: BackupPlaceId(Uuid::from_u128(7)),
            name: "Blue stick".to_string(),
            kind: PlaceKindView::UsbDrive,
        };
        let nas = BackupPlaceView {
            id: BackupPlaceId(Uuid::from_u128(8)),
            name: "NAS".to_string(),
            kind: PlaceKindView::Folder {
                path: PathBuf::from("/mnt/nas"),
            },
        };
        assert_round_trips(Command::RegisterUsbDrive {
            mount_path: PathBuf::from("/media/stick"),
            label: "Blue stick".to_string(),
        });
        assert_round_trips(CommandAccepted::UsbDriveRegistered(BackupPlaceId(
            Uuid::from_u128(7),
        )));
        assert_round_trips(QueryResult::BackupPlaces(vec![stick.clone(), nas]));
        assert_round_trips(Command::AddFolderPlace {
            name: "NAS".to_string(),
            path: PathBuf::from("/mnt/nas"),
        });
        assert_round_trips(CommandAccepted::PlaceAdded(BackupPlaceId(Uuid::from_u128(
            8,
        ))));
        assert_round_trips(Command::RenamePlace {
            id: stick.id,
            name: "Photos stick".to_string(),
        });
        assert_round_trips(Command::MoveFolderPlace {
            id: BackupPlaceId(Uuid::from_u128(8)),
            path: PathBuf::from("/mnt/server"),
        });
        assert_round_trips(Command::DeletePlace { id: stick.id });
        assert_round_trips(RejectionReason::FolderAlreadySaved {
            path: PathBuf::from("/mnt/nas"),
        });
        assert_round_trips(RejectionReason::NotAFolder);
        assert_round_trips(Query::GetBackupPlacesOverview);
        assert_round_trips(Query::GetLatestEntries {
            plan_id: BackupPlanId(Uuid::from_u128(3)),
        });
        assert_round_trips(QueryResult::BackupPlacesOverview(vec![
            BackupPlaceOverviewView {
                place: stick.clone(),
                used_by: vec!["Photos".to_string()],
                location: Some(PathBuf::from("/media/stick")),
                free_space_in_bytes: Some(64_000_000_000),
                capabilities: None,
            },
        ]));
        assert_round_trips(QueryResult::ConnectedDrives(vec![ConnectedDriveView {
            mount_path: PathBuf::from("/media/stick"),
            volume_label: "STICK".to_string(),
            registered: Some(stick),
            capabilities: Some(DestinationCapabilitiesView {
                supports_hard_links: false,
                supports_symbolic_links: false,
                maximum_file_size_in_bytes: Some(4_294_967_295),
            }),
        }]));
        assert_round_trips(RejectionReason::DriveCannotBeMarked {
            mount_path: PathBuf::from("/media/stick"),
            problem: FileProblemView::PermissionDenied,
        });
    }

    #[test]
    fn should_round_trip_plans_on_a_place_and_their_adoption() {
        assert_round_trips(Query::ListPlansOnPlace {
            folder: PathBuf::from("/mnt/nas"),
        });
        assert_round_trips(QueryResult::PlansOnPlace {
            folder: PathBuf::from("/mnt/nas"),
            plans: vec![PlanOnPlaceView {
                plan_id: plan_id(),
                plan_name: Some("Photos".to_string()),
                versions_to_keep: Some(3),
                newest_backup: Some(BackupOnPlaceView {
                    backed_up_at: "2026-05-12T08:00:00Z".parse().unwrap(),
                    computer_name: Some("desktop".to_string()),
                    source_names: vec!["photos".to_string()],
                }),
                is_set_up_here: false,
            }],
        });
        assert_round_trips(Command::AdoptPlan {
            adoption: PlanAdoptionView {
                plan_id: plan_id(),
                name: "Photos".to_string(),
                sources: vec![SourceView {
                    name: "photos".to_string(),
                    folder: PathBuf::from("/home/anna/Pictures"),
                }],
                destinations: vec![DestinationChoiceView::NewFolder {
                    path: PathBuf::from("/mnt/nas"),
                }],
                options: PlanOptionsView {
                    schedule: None,
                    versions_to_keep: 3,
                    usb_trigger_mode: UsbTriggerModeView::AskFirst,
                },
            },
        });
        assert_round_trips(Command::SyncPlanNow { plan_id: plan_id() });
        assert_round_trips(Event::AlreadyInSync { plan_id: plan_id() });
        assert_round_trips(Command::RunPlanNow {
            plan_id: plan_id(),
            even_if_sync_waits: true,
        });
        assert_round_trips(CommandRejected {
            reason: RejectionReason::SyncWaiting {
                waiting_sync: WaitingSyncView {
                    computer_name: "desktop".to_string(),
                    backed_up_at: "2026-05-12T08:00:00Z".parse().unwrap(),
                },
            },
        });
        assert_round_trips(Event::WaitingSyncChanged {
            plan_id: plan_id(),
            waiting_sync: Some(WaitingSyncView {
                computer_name: "desktop".to_string(),
                backed_up_at: "2026-05-12T08:00:00Z".parse().unwrap(),
            }),
        });
    }

    #[test]
    fn should_round_trip_newest_snapshots() {
        assert_round_trips(Query::ListNewestSnapshots { plan_id: plan_id() });
        assert_round_trips(QueryResult::NewestSnapshots(vec![NewestSnapshotView {
            destination: DestinationView {
                place_id: BackupPlaceId(Uuid::from_u128(8)),
                subfolder: None,
            },
            is_reachable: true,
            snapshot_folder: Some(PathBuf::from(
                "/mnt/nas/lazymum/plan/2026-05-12T10-00-00+0200",
            )),
        }]));
    }

    #[test]
    fn should_round_trip_query_results() {
        assert_round_trips(QueryResult::History(vec![HistoryEntryView {
            id: ExecutionRecordId(Uuid::from_u128(5)),
            plan_id: plan_id(),
            destination: Some(DestinationView {
                place_id: BackupPlaceId(Uuid::from_u128(8)),
                subfolder: None,
            }),
            trigger: TriggerView::Schedule,
            started_at: Timestamp::from_second(1_778_572_800).unwrap(),
            finished_at: Some(Timestamp::from_second(1_778_572_860).unwrap()),
            resumed_from: None,
            outcome: Some(OutcomeView::PartialFailure {
                failed_files: vec![
                    FailedFileView {
                        relative_path: "home/anna/mail.pst".to_string(),
                        problem: FileProblemView::PermissionDenied,
                    },
                    FailedFileView {
                        relative_path: "home/anna/movie.mkv".to_string(),
                        problem: FileProblemView::CannotStore {
                            reason: CannotStoreReasonView::ExceedsMaximumFileSize {
                                maximum_file_size_in_bytes: 4_294_967_295,
                            },
                        },
                    },
                ],
            }),
            is_backed_up: false,
            statistics: Some(StatisticsView {
                files_added: 2,
                bytes_copied: 100,
                ..StatisticsView::default()
            }),
            leaves_resumable_snapshot: false,
            is_unfinished_snapshot_discarded: false,
            replaced_local_files: vec!["anna/notes.txt".to_string()],
        }]));
        assert_round_trips(QueryResult::Failed {
            reason: RejectionReason::StorageUnavailable {
                message: "database is locked".to_string(),
            },
        });
    }

    #[test]
    fn should_round_trip_rejections() {
        assert_round_trips(CommandRejected {
            reason: RejectionReason::InUse {
                plan_names: vec!["Daily".to_string(), "Weekly".to_string()],
            },
        });
        assert_round_trips(CommandRejected {
            reason: RejectionReason::NestedSourceFolder {
                outer: PathBuf::from("/home/anna"),
                inner: PathBuf::from("/home/anna/photos"),
            },
        });
        assert_round_trips(CommandRejected {
            reason: RejectionReason::NotFound {
                kind: EntityKind::Plan,
            },
        });
        assert_round_trips(CommandAccepted::PlanCreated(plan_id()));
        assert_round_trips(CommandAccepted::Done);
    }

    #[test]
    fn should_round_trip_events() {
        assert_round_trips(Event::PlanReady {
            plan_id: plan_id(),
            device_id: BackupPlaceId(Uuid::from_u128(7)),
            drive_label: "Blue stick".to_string(),
        });
        assert_round_trips(Event::DriveDisconnected {
            device_id: BackupPlaceId(Uuid::from_u128(7)),
        });
        assert_round_trips(Event::DrivesChanged);
        let preferences = PreferencesView {
            language: Some(LanguageView::German),
            starts_with_computer: true,
        };
        assert_round_trips(Event::PreferencesChanged {
            preferences: preferences.clone(),
        });
        assert_round_trips(Command::SetPreferences {
            preferences: preferences.clone(),
        });
        assert_round_trips(QueryResult::Preferences(preferences));
        assert_round_trips(Event::BackupProgress {
            plan_id: plan_id(),
            destination: DestinationView {
                place_id: BackupPlaceId(Uuid::from_u128(8)),
                subfolder: None,
            },
            progress: ProgressView {
                files_completed: 3,
                total_files: 10,
                bytes_copied: 300,
                total_bytes: 1000,
                percent_complete: 30.0,
                estimated_time_remaining_in_seconds: Some(7),
            },
        });
        assert_round_trips(Event::RunRejected {
            plan_id: plan_id(),
            reason: RejectionReason::AlreadyRunning,
        });
        assert_round_trips(OutcomeView::Failed {
            reason: FailureView::InsufficientSpace {
                required_bytes: 2,
                available_bytes: 1,
            },
        });
    }
}
