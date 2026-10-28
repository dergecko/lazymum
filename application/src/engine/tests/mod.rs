use std::sync::Arc;
use std::time::Duration;

use api::ids::BackupPlanId;
use api::messages::{Command, CommandAccepted, CommandRejected, Event, Query, QueryResult};
use api::views::{
    DestinationChoiceView, HistoryEntryView, PlanChoicesView, ScheduleView, TriggerView,
    UsbTriggerModeView,
};
use jiff::SignedDuration;
use tokio::sync::broadcast;

use super::{EngineHandle, start_engine};
use crate::testing::in_memory_computer::test_computer_id;
use crate::testing::in_memory_ports::InMemoryPorts;
use crate::testing::paths::{absolute_path, at_second, path};

/// A plan backing up the folders to `/mnt/nas`, as the wizard would send it.
fn plan_choices(name: &str, source_folders: &[&str]) -> PlanChoicesView {
    PlanChoicesView {
        name: name.to_string(),
        source_folders: source_folders.iter().map(|folder| path(folder)).collect(),
        destinations: vec![DestinationChoiceView::NewFolder {
            path: path("/mnt/nas"),
        }],
        schedule: None,
        versions_to_keep: 3,
        usb_trigger_mode: UsbTriggerModeView::StartAtOnce,
    }
}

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

    async fn create_plan(&self, name: &str) -> BackupPlanId {
        self.create_scheduled_plan(name, None).await
    }

    async fn create_scheduled_plan(
        &self,
        name: &str,
        schedule: Option<ScheduleView>,
    ) -> BackupPlanId {
        let new_plan = PlanChoicesView {
            schedule,
            ..plan_choices(name, &["/home/anna"])
        };
        match self.command(Command::CreatePlan { plan: new_plan }).await {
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

/// Moves the clock on a second at a time until an event matches, whenever the watcher went to sleep.
async fn advance_until(fixture: &mut Fixture, matches: impl Fn(&Event) -> bool) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..100 {
        fixture.ports.clock.advance(SignedDuration::from_secs(1));
        while let Ok(Ok(event)) =
            tokio::time::timeout(Duration::from_millis(10), fixture.events.recv()).await
        {
            let is_match = matches(&event);
            events.push(event);
            if is_match {
                return events;
            }
        }
    }
    panic!("no matching event among {events:?}");
}

mod configuration;
mod drive_watcher;
mod drives;
mod runs;
mod schedules;
mod sync;
