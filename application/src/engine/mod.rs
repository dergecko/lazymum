//! The engine: receives commands and queries, runs plans and publishes events.

mod actor;
mod conversion;
mod runs;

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
        let engine_stopped = || CommandRejected {
            reason: RejectionReason::EngineStopped,
        };
        let (reply, answer) = oneshot::channel();
        if self
            .requests
            .send(Request::Command { command, reply })
            .is_err()
        {
            return Err(engine_stopped());
        }
        answer.await.unwrap_or_else(|_| Err(engine_stopped()))
    }

    /// Asks a question and waits for the answer.
    pub async fn query(&self, query: Query) -> QueryResult {
        let engine_stopped = || QueryResult::Failed {
            reason: RejectionReason::EngineStopped,
        };
        let (reply, answer) = oneshot::channel();
        if self.requests.send(Request::Query { query, reply }).is_err() {
            return engine_stopped();
        }
        answer.await.unwrap_or_else(|_| engine_stopped())
    }

    /// Receives the events published from now on.
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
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
