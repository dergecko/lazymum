//! The engine: receives commands and queries, runs plans and publishes events.

mod actor;
mod conversion;
mod runs;
mod scheduler;

use std::sync::Arc;

use api::messages::{
    Command, CommandAccepted, CommandRejected, Event, Query, QueryResult, RejectionReason,
};
use domain::ids::BackupPlanId;
use tokio::sync::{broadcast, mpsc, oneshot};

use crate::ports::Ports;
use actor::Engine;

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

#[cfg(test)]
mod tests;
