//! Noticing backups another computer made, so a sync is offered without restarting the app.

use std::collections::HashMap;
use std::sync::Arc;

use api::messages::Event;
use domain::ids::BackupPlanId;
use jiff::SignedDuration;
use tokio::sync::{broadcast, mpsc};

use super::Request;
use super::conversion::ToView;
use crate::ports::Ports;
use crate::ports::clock::Clock;
use crate::ports::repository::Repository;
use crate::use_cases::backup_run::{BackupRun, WaitingSync};

/// How often the destinations are looked at for another computer's newer backup.
const POLL_INTERVAL: SignedDuration = SignedDuration::from_secs(30);

/// Looks at every plan's destinations now and then and tells when a sync starts or stops waiting.
pub(super) struct SyncWatcher<P: Ports> {
    ports: Arc<P>,
    backup_run: Arc<BackupRun<P>>,
    events: broadcast::Sender<Event>,
    /// Only to notice that the engine stopped.
    requests: mpsc::WeakUnboundedSender<Request>,
    /// The sync waiting for each plan at the last look.
    known: HashMap<BackupPlanId, Option<WaitingSync>>,
}

impl<P: Ports> SyncWatcher<P> {
    pub(super) fn new(
        ports: Arc<P>,
        backup_run: Arc<BackupRun<P>>,
        events: broadcast::Sender<Event>,
        requests: mpsc::WeakUnboundedSender<Request>,
    ) -> Self {
        Self {
            ports,
            backup_run,
            events,
            requests,
            known: HashMap::new(),
        }
    }

    /// Watches until the engine stops. The first look waits, because the plan list tells the state at the start.
    pub(super) async fn run(mut self) {
        loop {
            let now = self.ports.clock().now().timestamp();
            let wake_time = now.checked_add(POLL_INTERVAL).unwrap_or(now);
            self.ports.clock().sleep_until(wake_time).await;
            if self.requests.upgrade().is_none() {
                return;
            }
            self.look().await;
        }
    }

    /// Publishes every plan whose waiting sync differs from the last look.
    ///
    /// A plan seen for the first time counts as having none, because the plan list already told about it.
    async fn look(&mut self) {
        // Plans that can't be read now are looked at again next time.
        let Ok(plans) = self.ports.plans().list().await else {
            return;
        };
        let mut known = HashMap::new();
        for plan in plans {
            let previous = self.known.remove(&plan.id()).flatten();
            let waiting = match self.backup_run.waiting_sync(plan.id()).await {
                Ok(waiting) => waiting,
                Err(_) => previous.clone(),
            };
            if waiting != previous {
                // No subscriber only means nobody is watching.
                let _ = self.events.send(Event::WaitingSyncChanged {
                    plan_id: plan.id().to_view(),
                    waiting_sync: waiting.as_ref().map(ToView::to_view),
                });
            }
            known.insert(plan.id(), waiting);
        }
        self.known = known;
    }
}
