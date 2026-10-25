//! Running, stopping and starting over plans, with the single-run guarantee.

use std::sync::Arc;

use api::messages::{CommandAccepted, Event, RejectionReason};
use domain::ids::{BackupPlanId, ExecutionRecordId};
use domain::run::execution_record::{ExecutionRecord, RunTrigger, SkipReason};
use jiff::{SignedDuration, Timestamp};
use tokio::sync::broadcast;
use tokio::sync::mpsc::{self, UnboundedReceiver};
use tokio_util::sync::CancellationToken;

use super::Request;
use super::actor::Engine;
use super::conversion::{IntoRejection, ToView};
use crate::ports::Ports;
use crate::ports::clock::Clock;
use crate::ports::id_generator::IdGenerator;
use crate::ports::repository::Repository;
use crate::use_cases::backup_run::{BackupRun, RunEvent};
use crate::use_cases::{EntityKind, find_existing};

/// Shortest time between two progress events of a destination, so the user interface isn't flooded.
const PROGRESS_INTERVAL: SignedDuration = SignedDuration::from_millis(100);

impl<P: Ports> Engine<P> {
    /// Starts the plan in the background unless it is already running.
    pub(super) async fn start_run(
        &mut self,
        plan_id: BackupPlanId,
        trigger: RunTrigger,
    ) -> Result<CommandAccepted, RejectionReason> {
        if self.running_plans.contains_key(&plan_id) {
            self.publish(Event::RunRejected {
                plan_id: plan_id.to_view(),
                reason: RejectionReason::AlreadyRunning,
            });
            return Err(RejectionReason::AlreadyRunning);
        }
        find_existing(self.ports.plans(), plan_id, EntityKind::Plan)
            .await
            .map_err(IntoRejection::into_rejection)?;

        let stop = CancellationToken::new();
        self.running_plans.insert(plan_id, stop.clone());
        let run = RunTask {
            backup_run: Arc::clone(&self.backup_run),
            ports: Arc::clone(&self.ports),
            events: self.events.clone(),
            requests: self.requests.clone(),
        };
        tokio::spawn(run.execute(plan_id, trigger, stop));
        Ok(CommandAccepted::Done)
    }

    /// Starts a plan whose schedule is due. A plan that is already running gets a skipped run in its history.
    pub(super) async fn start_scheduled_run(&mut self, plan_id: BackupPlanId) {
        let result = self.start_run(plan_id, RunTrigger::Schedule).await;
        if result != Err(RejectionReason::AlreadyRunning) {
            return;
        }
        let skipped = ExecutionRecord::skipped(
            ExecutionRecordId::from_uuid(self.ports.id_generator().new_uuid()),
            plan_id,
            RunTrigger::Schedule,
            self.ports.clock().now().timestamp(),
            SkipReason::AlreadyRunning,
        );
        // Without the record the slot only looks missed, and the next slot comes anyway.
        let _ = self.ports.history().save(&skipped).await;
    }

    /// Stops a running plan. What it wrote so far stays for the next run.
    pub(super) fn stop_run(
        &self,
        plan_id: BackupPlanId,
    ) -> Result<CommandAccepted, RejectionReason> {
        let stop = self
            .running_plans
            .get(&plan_id)
            .ok_or(RejectionReason::NotRunning)?;
        stop.cancel();
        Ok(CommandAccepted::Done)
    }

    /// Deletes the plan's unfinished snapshots, so the next run starts over.
    pub(super) async fn discard_unfinished_snapshots(
        &self,
        plan_id: BackupPlanId,
    ) -> Result<CommandAccepted, RejectionReason> {
        if self.running_plans.contains_key(&plan_id) {
            return Err(RejectionReason::AlreadyRunning);
        }
        self.backup_run
            .discard_unfinished_snapshots(plan_id)
            .await
            .map_err(IntoRejection::into_rejection)?;
        Ok(CommandAccepted::Done)
    }
}

/// One run in the background, reporting its events and releasing the plan at the end.
struct RunTask<P: Ports> {
    backup_run: Arc<BackupRun<P>>,
    ports: Arc<P>,
    events: broadcast::Sender<Event>,
    requests: mpsc::WeakUnboundedSender<Request>,
}

impl<P: Ports> RunTask<P> {
    async fn execute(self, plan_id: BackupPlanId, trigger: RunTrigger, stop: CancellationToken) {
        let (run_events, received_run_events) = mpsc::unbounded_channel();
        let backup_run = Arc::clone(&self.backup_run);
        // Its own task, so a panicking run still releases the plan below.
        let run =
            tokio::spawn(async move { backup_run.run(plan_id, trigger, run_events, stop).await });
        self.forward(plan_id, received_run_events).await;
        // Errors already ended up in the history or happened before anything started.
        let _ = run.await;

        let _ = self.events.send(Event::RunFinished {
            plan_id: plan_id.to_view(),
        });
        if let Some(requests) = self.requests.upgrade() {
            let _ = requests.send(Request::RunEnded { plan_id });
        }
    }

    /// Publishes the run's events until the run ends, at most one progress event per interval.
    async fn forward(&self, plan_id: BackupPlanId, mut received: UnboundedReceiver<RunEvent>) {
        let mut last_progress_at: Option<Timestamp> = None;
        while let Some(run_event) = received.recv().await {
            let event = match run_event {
                RunEvent::DestinationStarted {
                    destination,
                    is_resumed,
                    ..
                } => {
                    last_progress_at = None;
                    Event::RunStarted {
                        plan_id: plan_id.to_view(),
                        destination: destination.to_view(),
                        is_resumed,
                    }
                }
                RunEvent::Progress(update) => {
                    let now = self.ports.clock().now().timestamp();
                    let completes_destination =
                        update.progress.files_completed >= update.progress.total_files;
                    let is_due = last_progress_at
                        .is_none_or(|last| now.duration_since(last) >= PROGRESS_INTERVAL);
                    if !completes_destination && !is_due {
                        continue;
                    }
                    last_progress_at = Some(now);
                    Event::BackupProgress {
                        plan_id: plan_id.to_view(),
                        destination: update.destination.to_view(),
                        progress: update.progress.to_view(),
                    }
                }
                RunEvent::DestinationFinished(record) => Event::DestinationFinished {
                    plan_id: plan_id.to_view(),
                    entry: record.to_view(),
                },
            };
            let _ = self.events.send(event);
        }
    }
}
