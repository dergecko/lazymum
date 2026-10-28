//! Connects the user interface's channels to the engine.

use std::sync::mpsc;

use application::engine::EngineHandle;
use tokio::runtime::Handle;
use tokio::sync::broadcast::error::RecvError;
use ui::connection::{Connection, Incoming, Outgoing, Repainter};

/// Starts the tasks that carry messages between the user interface and the engine.
pub fn connect(engine: EngineHandle, runtime: &Handle, repainter: Repainter) -> Connection {
    let (outgoing_sender, mut outgoing) = tokio::sync::mpsc::unbounded_channel();
    let (incoming_sender, incoming) = mpsc::channel();

    let mut events = engine.subscribe();
    let event_sender = incoming_sender.clone();
    let event_repainter = repainter.clone();
    runtime.spawn(async move {
        loop {
            match events.recv().await {
                Ok(event) => deliver(
                    &event_sender,
                    &event_repainter,
                    Incoming::Event(Box::new(event)),
                ),
                // A slow window misses some progress updates, the next ones catch up.
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => break,
            }
        }
    });

    runtime.spawn(async move {
        // One request after the other, so answers arrive in the order the user acted.
        while let Some(message) = outgoing.recv().await {
            let answer = match message {
                Outgoing::Command {
                    request_id,
                    command,
                } => Incoming::CommandAnswered {
                    request_id,
                    result: engine.command(command).await,
                },
                Outgoing::Query { request_id, query } => Incoming::QueryAnswered {
                    request_id,
                    result: engine.query(query).await,
                },
            };
            deliver(&incoming_sender, &repainter, answer);
        }
    });

    Connection::new(outgoing_sender, incoming)
}

fn deliver(sender: &mpsc::Sender<Incoming>, repainter: &Repainter, incoming: Incoming) {
    // A closed window no longer needs messages.
    if sender.send(incoming).is_ok() {
        repainter.request_repaint();
    }
}
