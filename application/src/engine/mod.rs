//! The engine: receives commands and queries, runs plans and publishes events.

mod commands;
mod conversion;
mod drive_watcher;
mod queries;
mod runs;
mod scheduler;
mod sync_watcher;

use std::collections::HashMap;
use std::sync::Arc;

use api::messages::{
    Command, CommandAccepted, CommandRejected, Event, Query, QueryResult, RejectionReason,
};
use domain::ids::{BackupPlaceId, BackupPlanId};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::ports::Ports;
use crate::use_cases::backup_places::BackupPlaces;
use crate::use_cases::backup_run::BackupRun;
use crate::use_cases::configuration::Configuration;
use crate::use_cases::drives::Drives;
use crate::use_cases::interrupted_runs::InterruptedRuns;
use crate::use_cases::plans_on_place::PlansOnPlace;
use crate::use_cases::scheduled_runs::ScheduledRuns;
use drive_watcher::DriveWatcher;
use scheduler::Scheduler;
use sync_watcher::SyncWatcher;

/// How many events a slow subscriber may fall behind before it misses some.
const EVENT_BUFFER_SIZE: usize = 1024;

/// A request to the engine, with the channel for its answer.
enum Request {
    Command {
        command: Command,
        reply: oneshot::Sender<Result<CommandAccepted, CommandRejected>>,
    },
    Query {
        query: Query,
        reply: oneshot::Sender<QueryResult>,
    },
    /// A run task ended, so its plan may run again.
    RunEnded { plan_id: BackupPlanId },
    /// The plan's schedule is due.
    ScheduledRunDue { plan_id: BackupPlanId },
    /// Drives were plugged in or unplugged.
    DrivesChanged {
        plugged_in: Vec<BackupPlaceId>,
        unplugged: Vec<BackupPlaceId>,
    },
}

/// The user interface's connection to the engine. Cheap to clone.
#[derive(Clone)]
pub struct EngineHandle {
    requests: mpsc::UnboundedSender<Request>,
    events: broadcast::Sender<Event>,
}

impl EngineHandle {
    /// Sends a command and waits until the engine carried it out or refused it.
    pub async fn command(&self, command: Command) -> Result<CommandAccepted, CommandRejected> {
        self.request(
            |reply| Request::Command { command, reply },
            || {
                Err(CommandRejected {
                    reason: RejectionReason::EngineStopped,
                })
            },
        )
        .await
    }

    /// Asks a question and waits for the answer.
    pub async fn query(&self, query: Query) -> QueryResult {
        self.request(
            |reply| Request::Query { query, reply },
            || QueryResult::Failed {
                reason: RejectionReason::EngineStopped,
            },
        )
        .await
    }

    /// Receives the events published from now on.
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    /// Sends a request and waits for its answer, or `engine_stopped` when the engine is gone.
    async fn request<T>(
        &self,
        request: impl FnOnce(oneshot::Sender<T>) -> Request,
        engine_stopped: impl FnOnce() -> T,
    ) -> T {
        let (reply, answer) = oneshot::channel();
        let answer = match self.requests.send(request(reply)) {
            Ok(()) => answer.await.ok(),
            Err(_) => None,
        };
        answer.unwrap_or_else(engine_stopped)
    }
}

/// Starts the engine on the current Tokio runtime. It stops once every handle is dropped.
pub fn start_engine<P: Ports>(ports: Arc<P>) -> EngineHandle {
    let (requests, received_requests) = mpsc::unbounded_channel();
    let (events, _) = broadcast::channel(EVENT_BUFFER_SIZE);
    // Run tasks only hold a weak sender, so they don't keep the engine alive.
    let engine = Engine::new(ports, events.clone(), requests.downgrade());
    tokio::spawn(engine.run(received_requests));
    EngineHandle { requests, events }
}

/// The engine's state, owned by one task that handles one request after the other, so it needs no locks.
struct Engine<P: Ports> {
    ports: Arc<P>,
    configuration: Configuration<P>,
    drives: Drives<P>,
    backup_places: BackupPlaces<P>,
    plans_on_place: PlansOnPlace<P>,
    backup_run: Arc<BackupRun<P>>,
    scheduled_runs: Arc<ScheduledRuns<P>>,
    events: broadcast::Sender<Event>,
    requests: mpsc::WeakUnboundedSender<Request>,
    /// Plans currently running, with the token that stops them.
    running_plans: HashMap<BackupPlanId, CancellationToken>,
}

impl<P: Ports> Engine<P> {
    fn new(
        ports: Arc<P>,
        events: broadcast::Sender<Event>,
        requests: mpsc::WeakUnboundedSender<Request>,
    ) -> Self {
        Self {
            configuration: Configuration::new(Arc::clone(&ports)),
            drives: Drives::new(Arc::clone(&ports)),
            backup_places: BackupPlaces::new(Arc::clone(&ports)),
            plans_on_place: PlansOnPlace::new(Arc::clone(&ports)),
            backup_run: Arc::new(BackupRun::new(Arc::clone(&ports))),
            scheduled_runs: Arc::new(ScheduledRuns::new(Arc::clone(&ports))),
            ports,
            events,
            requests,
            running_plans: HashMap::new(),
        }
    }

    /// Handles requests until every handle is dropped.
    async fn run(mut self, mut requests: mpsc::UnboundedReceiver<Request>) {
        // Runs left open by an earlier session are closed before any request is handled.
        // If the history can't be read now, the next start tries again.
        let _ = InterruptedRuns::new(Arc::clone(&self.ports))
            .mark_interrupted_runs()
            .await;
        // Started only now, so a run missed while the app was closed resumes an interrupted snapshot.
        let scheduler = Scheduler::new(
            Arc::clone(&self.ports),
            Arc::clone(&self.scheduled_runs),
            self.requests.clone(),
            self.events.subscribe(),
        );
        tokio::spawn(scheduler.run());
        // Also after the interrupted runs, so a drive plugged in before the start resumes its snapshot.
        tokio::spawn(DriveWatcher::new(Arc::clone(&self.ports), self.requests.clone()).run());
        tokio::spawn(
            SyncWatcher::new(
                Arc::clone(&self.ports),
                Arc::clone(&self.backup_run),
                self.events.clone(),
                self.requests.clone(),
            )
            .run(),
        );
        while let Some(request) = requests.recv().await {
            match request {
                Request::Command { command, reply } => {
                    let result = self
                        .handle_command(command)
                        .await
                        .map_err(|reason| CommandRejected { reason });
                    // A caller that stopped waiting doesn't need the answer.
                    let _ = reply.send(result);
                }
                Request::Query { query, reply } => {
                    let _ = reply.send(self.answer(query).await);
                }
                Request::RunEnded { plan_id } => {
                    self.running_plans.remove(&plan_id);
                }
                Request::ScheduledRunDue { plan_id } => {
                    self.start_scheduled_run(plan_id).await;
                }
                Request::DrivesChanged {
                    plugged_in,
                    unplugged,
                } => {
                    self.react_to_changed_drives(plugged_in, unplugged).await;
                }
            }
        }
    }

    fn publish(&self, event: Event) {
        // No subscriber only means nobody is watching.
        let _ = self.events.send(event);
    }
}

#[cfg(test)]
mod tests;
