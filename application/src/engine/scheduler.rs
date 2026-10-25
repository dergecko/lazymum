//! Starting plans when their schedule is due, including runs missed while the app was closed.

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::Arc;

use api::messages::Event;
use domain::ids::BackupPlanId;
use jiff::{SignedDuration, Timestamp};
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::sync::mpsc;

use super::Request;
use crate::ports::Ports;
use crate::ports::clock::Clock;
use crate::use_cases::scheduled_runs::ScheduledRuns;

/// How long to wait before trying again when the history can't be read.
const RETRY_AFTER: SignedDuration = SignedDuration::from_secs(60);

/// Sleeps until the next plan is due and asks the engine to start it.
pub(super) struct Scheduler<P: Ports> {
    ports: Arc<P>,
    scheduled_runs: Arc<ScheduledRuns<P>>,
    requests: mpsc::WeakUnboundedSender<Request>,
    events: broadcast::Receiver<Event>,
    /// The time each plan was last started for, so a slot starts once while its run is being recorded.
    started_slots: HashMap<BackupPlanId, Timestamp>,
}

impl<P: Ports> Scheduler<P> {
    pub(super) fn new(
        ports: Arc<P>,
        scheduled_runs: Arc<ScheduledRuns<P>>,
        requests: mpsc::WeakUnboundedSender<Request>,
        events: broadcast::Receiver<Event>,
    ) -> Self {
        Self {
            ports,
            scheduled_runs,
            requests,
            events,
            started_slots: HashMap::new(),
        }
    }

    /// Starts due plans until the engine stops. The first pass catches up missed runs.
    pub(super) async fn run(mut self) {
        loop {
            let ControlFlow::Continue(wake_time) = self.start_due_plans().await else {
                return;
            };
            if self.wait_for_change(wake_time).await.is_break() {
                return;
            }
        }
    }

    /// Asks the engine to start every plan that is due and returns when the next one is due.
    ///
    /// Breaks once the engine is gone.
    async fn start_due_plans(&mut self) -> ControlFlow<(), Option<Timestamp>> {
        let now = self.ports.clock().now();
        let Ok(due_plans) = self.scheduled_runs.due_plans().await else {
            return ControlFlow::Continue(now.timestamp().checked_add(RETRY_AFTER).ok());
        };
        let mut wake_time = None;
        for due_plan in due_plans {
            let due_at = due_plan.due_at.timestamp();
            let is_started = self
                .started_slots
                .get(&due_plan.plan_id)
                .is_some_and(|started| due_at <= *started);
            if is_started {
                continue;
            }
            if due_at <= now.timestamp() {
                let request = Request::ScheduledRunDue {
                    plan_id: due_plan.plan_id,
                };
                let is_sent = self
                    .requests
                    .upgrade()
                    .is_some_and(|requests| requests.send(request).is_ok());
                if !is_sent {
                    return ControlFlow::Break(());
                }
                self.started_slots.insert(due_plan.plan_id, due_at);
            } else if wake_time.is_none_or(|earliest| due_at < earliest) {
                wake_time = Some(due_at);
            }
        }
        ControlFlow::Continue(wake_time)
    }

    /// Waits until `wake_time`, a changed configuration or a finished run. Breaks once the engine is gone.
    async fn wait_for_change(&mut self, wake_time: Option<Timestamp>) -> ControlFlow<()> {
        let clock = self.ports.clock();
        let sleep = async {
            match wake_time {
                Some(wake_time) => clock.sleep_until(wake_time).await,
                None => std::future::pending().await,
            }
        };
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                () = &mut sleep => return ControlFlow::Continue(()),
                event = self.events.recv() => match event {
                    Ok(Event::ConfigurationChanged | Event::RunFinished { .. })
                    | Err(RecvError::Lagged(_)) => return ControlFlow::Continue(()),
                    Ok(_) => {}
                    Err(RecvError::Closed) => return ControlFlow::Break(()),
                },
            }
        }
    }
}
