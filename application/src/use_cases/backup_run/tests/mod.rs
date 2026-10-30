use std::num::NonZeroU8;
use std::sync::Arc;

use domain::absolute_path::AbsolutePath;
use domain::configuration::retention_policy::RetentionPolicy;
use domain::ids::{BackupPlaceId, BackupPlanId, ExecutionRecordId};
use domain::name::Name;
use domain::relative_path::RelativePath;
use domain::run::execution_record::{
    ExecutionRecord, FailedFile, FailureReason, FileProblem, RunOutcome, RunTrigger,
};
use domain::snapshot::plan_folder::PLAN_MARKER_FILE_NAME;
use domain::snapshot::plan_marker::PlanMarker;
use domain::usb::marker_file::Marker;
use jiff::SignedDuration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::{BackupRun, NewestSnapshot, RunEvent, RunProgress, RunScope};
use crate::ports::file_system::FileSystem;
use crate::ports::mounted_volumes::MountedVolume;
use crate::ports::repository::Repository;
use crate::testing::in_memory_computer::test_computer_id;
use crate::testing::in_memory_ports::InMemoryPorts;
use crate::testing::paths::{absolute_path, at_second};
use crate::testing::places::folder_destination;
use crate::testing::stored_plan::StoredPlan;
use crate::use_cases::EntityKind;
use crate::use_cases::LookupError;

/// Name of the first snapshot, taken at the fixture's start time.
const FIRST_SNAPSHOT: &str = "2026-05-12T10-00-00+0200";

fn relative_path(text: &str) -> RelativePath {
    RelativePath::new(text).unwrap()
}

/// Where a source file ends up inside a snapshot, which mirrors its full path.
/// Where a file below the source `/home/anna` is stored in a snapshot, under the source's name.
fn stored_as(source_path: &str) -> RelativePath {
    let inside_source = source_path
        .strip_prefix("/home/anna/")
        .expect("test sources are below /home/anna");
    relative_path(&format!("anna/{inside_source}"))
}

/// The marker the fixture's plan "Daily", keeping 3 versions, gets in its folder.
fn daily_marker(plan_id: BackupPlanId) -> PlanMarker {
    PlanMarker {
        plan_id,
        plan_name: Some(Name::new("Daily").unwrap()),
        retention_policy: Some(RetentionPolicy::new(NonZeroU8::new(3).unwrap())),
    }
}

struct Fixture {
    ports: Arc<InMemoryPorts>,
    backup_run: BackupRun<InMemoryPorts>,
}

impl Fixture {
    fn new() -> Self {
        // Ids from the generator start at 1, stored test data uses 100 and up.
        let ports = Arc::new(InMemoryPorts::starting_at(
            "2026-05-12T10:00[Europe/Berlin]".parse().unwrap(),
        ));
        ports.file_system.add_directory(&absolute_path("/mnt/nas"));
        ports.file_system.add_directory(&absolute_path("/mnt/usb"));
        ports.computer_ids.set(test_computer_id());
        let backup_run = BackupRun::new(Arc::clone(&ports));
        Self { ports, backup_run }
    }

    async fn store_plan(
        &self,
        source_folders: &[&str],
        destination_folders: &[&str],
        versions_to_keep: u8,
    ) -> BackupPlanId {
        StoredPlan::default()
            .backing_up(source_folders)
            .to(destination_folders)
            .keeping(versions_to_keep)
            .store(&self.ports)
            .await
            .id()
    }

    fn add_source_file(&self, path: &str, contents: &[u8], modified_second: i64) {
        self.ports
            .file_system
            .add_file(&absolute_path(path), contents, at_second(modified_second));
    }

    async fn run(&self, plan_id: BackupPlanId) -> (Vec<ExecutionRecord>, Vec<RunProgress>) {
        self.run_with_stop(plan_id, CancellationToken::new()).await
    }

    async fn run_with_stop(
        &self,
        plan_id: BackupPlanId,
        stop: CancellationToken,
    ) -> (Vec<ExecutionRecord>, Vec<RunProgress>) {
        let (records, events) = self.run_collecting_events(plan_id, stop).await;
        let progress = events
            .into_iter()
            .filter_map(|event| match event {
                RunEvent::Progress(progress) => Some(progress),
                _ => None,
            })
            .collect();
        (records, progress)
    }

    async fn run_collecting_events(
        &self,
        plan_id: BackupPlanId,
        stop: CancellationToken,
    ) -> (Vec<ExecutionRecord>, Vec<RunEvent>) {
        self.run_in_scope(plan_id, RunScope::AllDestinations, stop)
            .await
    }

    /// Runs the plan only on the destinations on the drive `device_id`.
    async fn run_only_to_drive(
        &self,
        plan_id: BackupPlanId,
        device_id: u128,
    ) -> Vec<ExecutionRecord> {
        let scope = RunScope::OnlyDrive(BackupPlaceId::from_uuid(Uuid::from_u128(device_id)));
        self.run_in_scope(plan_id, scope, CancellationToken::new())
            .await
            .0
    }

    async fn run_in_scope(
        &self,
        plan_id: BackupPlanId,
        scope: RunScope,
        stop: CancellationToken,
    ) -> (Vec<ExecutionRecord>, Vec<RunEvent>) {
        let (event_sender, mut event_receiver) = mpsc::unbounded_channel();
        let records = self
            .backup_run
            .run(plan_id, RunTrigger::Manual, scope, event_sender, stop)
            .await
            .unwrap();
        let mut events = Vec::new();
        while let Ok(event) = event_receiver.try_recv() {
            events.push(event);
        }
        (records, events)
    }

    /// The folder of the fixture's plan, named after it. Panics if another plan's marker is in it.
    fn plan_folder(&self, destination: &str, plan_id: BackupPlanId) -> AbsolutePath {
        let plan_folder = absolute_path(destination).join(&relative_path("lazymum/Daily"));
        if let Some(marker) = self.ports.file_system.plan_marker(&plan_folder) {
            assert_eq!(marker.plan_id, plan_id);
        }
        plan_folder
    }

    fn snapshot_file(
        &self,
        destination: &str,
        plan_id: BackupPlanId,
        snapshot: &str,
        source_path: &str,
    ) -> AbsolutePath {
        self.plan_folder(destination, plan_id)
            .join(&relative_path(snapshot))
            .join(&stored_as(source_path))
    }

    /// Puts a file into a snapshot folder directly, e.g. to simulate an unfinished run.
    fn add_snapshot_file(
        &self,
        destination: &str,
        plan_id: BackupPlanId,
        snapshot: &str,
        source_path: &str,
        contents: &[u8],
        modified_second: i64,
    ) {
        let path = self.snapshot_file(destination, plan_id, snapshot, source_path);
        self.ports
            .file_system
            .add_file(&path, contents, at_second(modified_second));
        self.mark_plan_folder(destination, plan_id);
    }

    /// Mounts a registered drive at `mount_path`, with its marker at the root.
    fn plug_in_drive(&self, device_id: u128, mount_path: &str) {
        let marker = Marker {
            place_id: BackupPlaceId::from_uuid(Uuid::from_u128(device_id)),
        };
        self.ports
            .file_system
            .add_drive_marker(&absolute_path(mount_path), marker);
        self.ports.mounted_volumes.mount(MountedVolume {
            mount_path: absolute_path(mount_path),
            label: "STICK".to_string(),
            could_be_external: true,
        });
    }

    /// Mounts an unplugged drive again with everything it held.
    fn plug_in_again(&self, mount_path: &str) {
        self.ports.file_system.plug_in(&absolute_path(mount_path));
        self.ports.mounted_volumes.mount(MountedVolume {
            mount_path: absolute_path(mount_path),
            label: "STICK".to_string(),
            could_be_external: true,
        });
    }

    /// Writes the plan's marker into its folder, as the first run on the destination does.
    fn mark_plan_folder(&self, destination: &str, plan_id: BackupPlanId) {
        self.ports.file_system.add_plan_marker(
            &self.plan_folder(destination, plan_id),
            PlanMarker {
                plan_id,
                plan_name: None,
                retention_policy: None,
            },
        );
    }

    /// Stores an earlier attempt on the destination that ended with `outcome`.
    async fn store_earlier_attempt(
        &self,
        id: u128,
        plan_id: BackupPlanId,
        destination: &str,
        outcome: RunOutcome,
    ) -> ExecutionRecordId {
        let mut record = ExecutionRecord::start(
            ExecutionRecordId::from_uuid(Uuid::from_u128(id)),
            plan_id,
            folder_destination(destination),
            RunTrigger::Manual,
            at_second(id as i64),
            None,
        );
        record
            .finish(outcome, Default::default(), at_second(id as i64 + 1))
            .unwrap();
        self.ports.history.save(&record).await.unwrap();
        record.id()
    }

    /// Names in the plan folder, without the marker file.
    async fn snapshot_names(&self, destination: &str, plan_id: BackupPlanId) -> Vec<String> {
        let mut names = self
            .ports
            .file_system
            .list_directory_names(&self.plan_folder(destination, plan_id))
            .await
            .unwrap_or_default();
        names.retain(|name| name != PLAN_MARKER_FILE_NAME);
        names
    }
}

/// A stop token that is triggered when the run starts copying the file at `source_path`.
fn stop_when_copying(fixture: &Fixture, source_path: &str) -> CancellationToken {
    let stop = CancellationToken::new();
    let trigger = stop.clone();
    let watched = absolute_path(source_path);
    fixture.ports.file_system.run_before_copy(move |source| {
        if *source == watched {
            trigger.cancel();
        }
    });
    stop
}

/// An unfinished snapshot started an hour before the fixture's start time.
const UNFINISHED_NAME: &str = "2026-05-12T09-00-00+0200";

/// The folder name of a snapshot this computer is still writing.
fn unfinished(name: &str) -> String {
    format!("{name}.partial-{}", test_computer_id())
}

mod manifests;
mod newest_snapshots;
mod plan_folders;
mod resume;
mod snapshots;
mod start_over;
mod stop;
mod sync;
mod usb_drives;
