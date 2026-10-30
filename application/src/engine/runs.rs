//! Running, stopping and starting over plans, with the single-run guarantee.

use std::sync::Arc;

use api::messages::{CommandAccepted, Event, RejectionReason};
use domain::ids::BackupPlanId;
use domain::run::execution_record::RunTrigger;
use domain::run::plan_health::PlanHealth;
use jiff::{SignedDuration, Timestamp};
use tokio::sync::broadcast;
use tokio::sync::mpsc::{self, UnboundedReceiver};
use tokio_util::sync::CancellationToken;

use super::Engine;
use super::Request;
use super::conversion::ToView;
use crate::ports::Ports;
use crate::ports::clock::Clock;
use crate::use_cases::backup_run::{BackupRun, RunEvent, RunScope, SyncOutcome};
use crate::use_cases::{EntityKind, find_existing};

/// Shortest time between two progress events of a destination, so the user interface isn't flooded.
const PROGRESS_INTERVAL: SignedDuration = SignedDuration::from_millis(100);

impl<P: Ports> Engine<P> {
    /// Starts the plan in the background unless it is already running.
    pub(super) async fn start_run(
        &mut self,
        plan_id: BackupPlanId,
        trigger: RunTrigger,
        scope: RunScope,
    ) -> Result<CommandAccepted, RejectionReason> {
        self.start_in_background(plan_id, RunKind::Backup { trigger, scope })
            .await
    }

    /// Starts syncing the plan in the background unless it is already running.
    pub(super) async fn start_sync(
        &mut self,
        plan_id: BackupPlanId,
    ) -> Result<CommandAccepted, RejectionReason> {
        self.start_in_background(plan_id, RunKind::Sync).await
    }

    /// Starts a backup or sync in the background. A plan never runs twice at a time, whatever the kind.
    async fn start_in_background(
        &mut self,
        plan_id: BackupPlanId,
        kind: RunKind,
    ) -> Result<CommandAccepted, RejectionReason> {
        if self.running_plans.contains_key(&plan_id) {
            self.publish(Event::RunRejected {
                plan_id: plan_id.to_view(),
                reason: RejectionReason::AlreadyRunning,
            });
            return Err(RejectionReason::AlreadyRunning);
        }
        find_existing(self.ports.plans(), plan_id, EntityKind::Plan).await?;

        let stop = CancellationToken::new();
        self.running_plans.insert(plan_id, stop.clone());
        let run = BackgroundRun {
            backup_run: Arc::clone(&self.backup_run),
            ports: Arc::clone(&self.ports),
            events: self.events.clone(),
            requests: self.requests.clone(),
        };
        tokio::spawn(run.execute(plan_id, kind, stop));
        Ok(CommandAccepted::Done)
    }

    /// Starts a plan whose schedule is due. A plan that is already running gets a skipped run in its history.
    pub(super) async fn start_scheduled_run(&mut self, plan_id: BackupPlanId) {
        let result = self
            .start_run(plan_id, RunTrigger::Schedule, RunScope::AllDestinations)
            .await;
        if result != Err(RejectionReason::AlreadyRunning) {
            return;
        }
        // Without the record the slot only looks missed, and the next slot comes anyway.
        if let Ok(skipped) = self.scheduled_runs.record_skipped_run(plan_id).await {
            self.publish(Event::RunSkipped {
                plan_id: plan_id.to_view(),
                entry: skipped.to_view(),
            });
        }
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
            .await?;
        Ok(CommandAccepted::Done)
    }
}

/// What runs in the background.
enum RunKind {
    /// A backup started by `trigger`, on the destinations in `scope`.
    Backup {
        trigger: RunTrigger,
        scope: RunScope,
    },
    /// A sync from another computer's newest backup.
    Sync,
}

/// One run in the background, reporting its events and releasing the plan at the end.
struct BackgroundRun<P: Ports> {
    backup_run: Arc<BackupRun<P>>,
    ports: Arc<P>,
    events: broadcast::Sender<Event>,
    requests: mpsc::WeakUnboundedSender<Request>,
}

impl<P: Ports> BackgroundRun<P> {
    async fn execute(self, plan_id: BackupPlanId, kind: RunKind, stop: CancellationToken) {
        let (run_events, received_run_events) = mpsc::unbounded_channel();
        let backup_run = Arc::clone(&self.backup_run);
        // Its own task, so a panicking run still releases the plan below.
        let run = tokio::spawn(async move {
            match kind {
                RunKind::Backup { trigger, scope } => backup_run
                    .run(plan_id, trigger, scope, run_events, stop)
                    .await
                    .map(|_| None),
                RunKind::Sync => backup_run.sync(plan_id, run_events, stop).await.map(Some),
            }
        });
        self.forward(plan_id, received_run_events).await;
        // Errors already ended up in the history or happened before anything started.
        if let Ok(Ok(Some(SyncOutcome::UpToDate))) = run.await {
            let _ = self.events.send(Event::AlreadyInSync {
                plan_id: plan_id.to_view(),
            });
        }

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
                RunEvent::DestinationFinished(record) => {
                    // A history that can't be read now still shows this destination's result.
                    let latest = self
                        .backup_run
                        .latest_records(plan_id)
                        .await
                        .unwrap_or_else(|_| vec![record.clone()]);
                    Event::DestinationFinished {
                        plan_id: plan_id.to_view(),
                        entry: record.to_view(),
                        health: PlanHealth::of(&latest).to_view(),
                    }
                }
                RunEvent::Skipped(record) => Event::RunSkipped {
                    plan_id: plan_id.to_view(),
                    entry: record.to_view(),
                },
            };
            let _ = self.events.send(event);
        }
    }
}
