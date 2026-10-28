//! The user interface's end of the connection to the engine, made of `api` messages only.

use std::sync::mpsc::Receiver;
use std::sync::{Arc, OnceLock};

use api::messages::{Command, CommandAccepted, CommandRejected, Event, Query, QueryResult};
use tokio::sync::mpsc::UnboundedSender;

/// Pairs an answer with the request it answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RequestId(pub u64);

/// A message from the user interface to the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outgoing {
    /// A change the user asks for.
    Command {
        /// Repeated in the answer.
        request_id: RequestId,
        /// The command.
        command: Command,
    },
    /// A question to the engine.
    Query {
        /// Repeated in the answer.
        request_id: RequestId,
        /// The query.
        query: Query,
    },
}

/// A message from the engine to the user interface.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    /// The engine carried out or refused a command.
    CommandAnswered {
        /// The request this answers.
        request_id: RequestId,
        /// The engine's answer.
        result: Result<CommandAccepted, CommandRejected>,
    },
    /// The engine answered a query.
    QueryAnswered {
        /// The request this answers.
        request_id: RequestId,
        /// The engine's answer.
        result: QueryResult,
    },
    /// Something happened in the engine.
    Event(Box<Event>),
}

/// Both directions of the connection, as the user interface uses them.
pub struct Connection {
    outgoing: UnboundedSender<Outgoing>,
    incoming: Receiver<Incoming>,
}

impl Connection {
    /// Joins the two channels that carry messages to and from the engine.
    pub fn new(outgoing: UnboundedSender<Outgoing>, incoming: Receiver<Incoming>) -> Self {
        Self { outgoing, incoming }
    }

    /// Hands messages to the engine. Messages to a stopped engine are dropped.
    pub fn send(&self, messages: impl IntoIterator<Item = Outgoing>) {
        for message in messages {
            let _ = self.outgoing.send(message);
        }
    }

    /// Messages that arrived since the last call, without waiting.
    pub fn received(&self) -> impl Iterator<Item = Incoming> + '_ {
        self.incoming.try_iter()
    }
}

/// Wakes the user interface when the engine sends something, so it only redraws on change.
#[derive(Debug, Clone, Default)]
pub struct Repainter {
    context: Arc<OnceLock<eframe::egui::Context>>,
}

impl Repainter {
    /// Asks the user interface to redraw. Does nothing before the window exists.
    pub fn request_repaint(&self) {
        if let Some(context) = self.context.get() {
            context.request_repaint();
        }
    }

    pub(crate) fn attach(&self, context: eframe::egui::Context) {
        let _ = self.context.set(context);
    }
}
