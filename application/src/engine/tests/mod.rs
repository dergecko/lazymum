use std::sync::Arc;
use std::time::Duration;

use api::ids::{BackupPlanId, DestinationGroupId, SourceGroupId};
use api::messages::{Command, CommandAccepted, CommandRejected, Event, Query, QueryResult};
use api::views::{HistoryEntryView, PlanSettingsView, ScheduleView, UsbTriggerModeView};
use tokio::sync::broadcast;

use super::{EngineHandle, start_engine};
use crate::ports::repository::Repository as _;
use crate::testing::in_memory_computer::test_computer_id;
use crate::testing::in_memory_ports::InMemoryPorts;
use crate::testing::paths::{absolute_path, at_second, path};
use crate::testing::places::{folder_destination_view, folder_place};

/// Longest a test waits for the engine before failing instead of hanging.
const PATIENCE: Duration = Duration::from_secs(5);

fn ports() -> Arc<InMemoryPorts> {
    let ports = Arc::new(InMemoryPorts::starting_at(
        "2026-05-12T10:00[Europe/Berlin]".parse().unwrap(),
    ));
    ports
        .file_system
        .add_directory(&absolute_path("/home/anna"));
    ports.file_system.add_directory(&absolute_path("/mnt/nas"));
    ports.computer_ids.set(test_computer_id());
    ports
}

struct Fixture {
    ports: Arc<InMemoryPorts>,
    engine: EngineHandle,
    events: broadcast::Receiver<Event>,
}

impl Fixture {
    fn new() -> Self {
        Self::on(ports())
    }

    fn on(ports: Arc<InMemoryPorts>) -> Self {
        let engine = start_engine(Arc::clone(&ports));
        let events = engine.subscribe();
        Self {
            ports,
            engine,
            events,
        }
    }

    async fn command(&self, command: Command) -> Result<CommandAccepted, CommandRejected> {
        tokio::time::timeout(PATIENCE, self.engine.command(command))
            .await
            .expect("the engine answers commands")
    }

    async fn query(&self, query: Query) -> QueryResult {
        tokio::time::timeout(PATIENCE, self.engine.query(query))
            .await
            .expect("the engine answers queries")
    }

    async fn create_source_group(&self, name: &str, folder: &str) -> SourceGroupId {
        match self
            .command(Command::CreateSourceGroup {
                name: name.to_string(),
                source_folders: vec![path(folder)],
            })
            .await
        {
            Ok(CommandAccepted::SourceGroupCreated(id)) => id,
            other => panic!("source group not created: {other:?}"),
        }
    }

    async fn create_destination_group(&self, name: &str, folder: &str) -> DestinationGroupId {
        self.ports
            .backup_places
            .save(&folder_place(folder))
            .await
            .unwrap();
        match self
            .command(Command::CreateDestinationGroup {
                name: name.to_string(),
                destinations: vec![folder_destination_view(folder)],
            })
            .await
        {
            Ok(CommandAccepted::DestinationGroupCreated(id)) => id,
            other => panic!("destination group not created: {other:?}"),
        }
    }

    async fn create_plan(&self, name: &str) -> BackupPlanId {
        self.create_scheduled_plan(name, None).await
    }

    async fn create_scheduled_plan(
        &self,
        name: &str,
        schedule: Option<ScheduleView>,
    ) -> BackupPlanId {
        let source_group_id = self
            .create_source_group(&format!("{name} sources"), "/home/anna")
            .await;
        let destination_group_id = self
            .create_destination_group(&format!("{name} destinations"), "/mnt/nas")
            .await;
        match self
            .command(Command::CreatePlan {
                settings: PlanSettingsView {
                    name: name.to_string(),
                    source_group_id,
                    destination_group_id,
                    schedule,
                    versions_to_keep: 3,
                    usb_trigger_mode: UsbTriggerModeView::StartAtOnce,
                },
            })
            .await
        {
            Ok(CommandAccepted::PlanCreated(id)) => id,
            other => panic!("plan not created: {other:?}"),
        }
    }

    /// Events published so far, without waiting.
    fn published_events(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            events.push(event);
        }
        events
    }

    /// Events up to and including the end of the plan's run.
    async fn events_until_run_finished(&mut self, plan_id: BackupPlanId) -> Vec<Event> {
        let mut events = Vec::new();
        loop {
            let event = tokio::time::timeout(PATIENCE, self.events.recv())
                .await
                .expect("the run finishes")
                .expect("no events were missed");
            let is_end = event == Event::RunFinished { plan_id };
            events.push(event);
            if is_end {
                return events;
            }
        }
    }

    async fn history(&self, plan_id: BackupPlanId) -> Vec<HistoryEntryView> {
        match self
            .query(Query::GetHistory {
                plan_id,
                page_number: 0,
                page_size: 50,
            })
            .await
        {
            QueryResult::History(entries) => entries,
            other => panic!("no history: {other:?}"),
        }
    }
}

mod configuration;
mod drive_watcher;
mod drives;
mod runs;
mod schedules;
