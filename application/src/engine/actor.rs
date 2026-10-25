//! The engine's actor: handles one request after the other, so its state needs no locks.

use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::Arc;

use api::messages::{
    Command, CommandAccepted, CommandRejected, Event, Query, QueryResult, RejectionReason,
};
use domain::ids::BackupPlanId;
use domain::name::Name;
use domain::run::execution_record::RunTrigger;
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;

use super::Request;
use super::conversion::{IntoDomain, IntoRejection, ToView, TryIntoDomain};
use super::scheduler::Scheduler;
use crate::ports::Ports;
use crate::ports::history_repository::{HistoryRepository, Page};
use crate::ports::repository::Repository;
use crate::use_cases::backup_run::BackupRun;
use crate::use_cases::configuration::{Configuration, ConfigurationError};
use crate::use_cases::interrupted_runs::InterruptedRuns;
use crate::use_cases::scheduled_runs::ScheduledRuns;

/// The engine's state, owned by its actor task.
pub(super) struct Engine<P: Ports> {
    pub(super) ports: Arc<P>,
    configuration: Configuration<P>,
    pub(super) backup_run: Arc<BackupRun<P>>,
    pub(super) scheduled_runs: Arc<ScheduledRuns<P>>,
    pub(super) events: broadcast::Sender<Event>,
    pub(super) requests: mpsc::WeakUnboundedSender<Request>,
    /// Plans currently running, with the token that stops them.
    pub(super) running_plans: HashMap<BackupPlanId, CancellationToken>,
}

impl<P: Ports> Engine<P> {
    pub(super) fn new(
        ports: Arc<P>,
        events: broadcast::Sender<Event>,
        requests: mpsc::WeakUnboundedSender<Request>,
    ) -> Self {
        Self {
            configuration: Configuration::new(Arc::clone(&ports)),
            backup_run: Arc::new(BackupRun::new(Arc::clone(&ports))),
            scheduled_runs: Arc::new(ScheduledRuns::new(Arc::clone(&ports))),
            ports,
            events,
            requests,
            running_plans: HashMap::new(),
        }
    }

    /// Handles requests until every handle is dropped.
    pub(super) async fn run(mut self, mut requests: mpsc::UnboundedReceiver<Request>) {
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
            }
        }
    }

    async fn handle_command(
        &mut self,
        command: Command,
    ) -> Result<CommandAccepted, RejectionReason> {
        let configuration = &self.configuration;
        match command {
            Command::CreateSourceGroup {
                name,
                source_folders,
            } => {
                let result = configuration
                    .create_source_group(name.try_into_domain()?, source_folders.try_into_domain()?)
                    .await;
                self.accept_change(result, |id| {
                    CommandAccepted::SourceGroupCreated(id.to_view())
                })
            }
            Command::UpdateSourceGroup {
                id,
                name,
                source_folders,
            } => {
                let result = configuration
                    .update_source_group(
                        id.into_domain(),
                        name.try_into_domain()?,
                        source_folders.try_into_domain()?,
                    )
                    .await;
                self.accept_done(result)
            }
            Command::DeleteSourceGroup { id } => {
                let result = configuration.delete_source_group(id.into_domain()).await;
                self.accept_done(result)
            }
            Command::CreateDestinationGroup { name, destinations } => {
                let result = configuration
                    .create_destination_group(
                        name.try_into_domain()?,
                        destinations.try_into_domain()?,
                    )
                    .await;
                self.accept_change(result, |id| {
                    CommandAccepted::DestinationGroupCreated(id.to_view())
                })
            }
            Command::UpdateDestinationGroup {
                id,
                name,
                destinations,
            } => {
                let result = configuration
                    .update_destination_group(
                        id.into_domain(),
                        name.try_into_domain()?,
                        destinations.try_into_domain()?,
                    )
                    .await;
                self.accept_done(result)
            }
            Command::DeleteDestinationGroup { id } => {
                let result = configuration
                    .delete_destination_group(id.into_domain())
                    .await;
                self.accept_done(result)
            }
            Command::CreatePlan { settings } => {
                let result = configuration.create_plan(settings.try_into_domain()?).await;
                self.accept_change(result, |id| CommandAccepted::PlanCreated(id.to_view()))
            }
            Command::CreatePlanWithNewGroups { new_plan } => {
                let result = configuration
                    .create_plan_with_new_groups(new_plan.try_into_domain()?)
                    .await;
                self.accept_change(result, |id| CommandAccepted::PlanCreated(id.to_view()))
            }
            Command::UpdatePlan { id, settings } => {
                let result = configuration
                    .update_plan(id.into_domain(), settings.try_into_domain()?)
                    .await;
                self.accept_done(result)
            }
            Command::DeletePlan { id } => {
                let result = configuration.delete_plan(id.into_domain()).await;
                self.accept_done(result)
            }
            Command::SetPlanEnabled { id, is_enabled } => {
                let result = configuration
                    .set_plan_enabled(id.into_domain(), is_enabled)
                    .await;
                self.accept_done(result)
            }
            Command::RunPlanNow { plan_id } => {
                self.start_run(plan_id.into_domain(), RunTrigger::Manual)
                    .await
            }
            Command::StopRun { plan_id } => self.stop_run(plan_id.into_domain()),
            Command::DiscardUnfinishedBackup { plan_id } => {
                self.discard_unfinished_snapshots(plan_id.into_domain())
                    .await
            }
        }
    }

    /// Announces a successful configuration change, or turns its error into a rejection.
    fn accept_change<T>(
        &self,
        result: Result<T, ConfigurationError>,
        accepted: impl FnOnce(T) -> CommandAccepted,
    ) -> Result<CommandAccepted, RejectionReason> {
        let value = result.map_err(IntoRejection::into_rejection)?;
        self.publish(Event::ConfigurationChanged);
        Ok(accepted(value))
    }

    /// Like [`Engine::accept_change`] for changes that create nothing.
    fn accept_done(
        &self,
        result: Result<(), ConfigurationError>,
    ) -> Result<CommandAccepted, RejectionReason> {
        self.accept_change(result, |()| CommandAccepted::Done)
    }

    pub(super) fn publish(&self, event: Event) {
        // No subscriber only means nobody is watching.
        let _ = self.events.send(event);
    }

    async fn answer(&self, query: Query) -> QueryResult {
        self.try_answer(query)
            .await
            .unwrap_or_else(|reason| QueryResult::Failed { reason })
    }

    async fn try_answer(&self, query: Query) -> Result<QueryResult, RejectionReason> {
        let by_name = |name: &Name| name.as_str().to_lowercase();
        Ok(match query {
            Query::ListSourceGroups => {
                let mut groups = self
                    .ports
                    .source_groups()
                    .list()
                    .await
                    .map_err(IntoRejection::into_rejection)?;
                groups.sort_by_key(|group| by_name(group.name()));
                QueryResult::SourceGroups(groups.to_view())
            }
            Query::ListDestinationGroups => {
                let mut groups = self
                    .ports
                    .destination_groups()
                    .list()
                    .await
                    .map_err(IntoRejection::into_rejection)?;
                groups.sort_by_key(|group| by_name(group.name()));
                QueryResult::DestinationGroups(groups.to_view())
            }
            Query::ListPlans => {
                let mut plans = self
                    .ports
                    .plans()
                    .list()
                    .await
                    .map_err(IntoRejection::into_rejection)?;
                plans.sort_by_key(|plan| by_name(plan.name()));
                let due_plans = self
                    .scheduled_runs
                    .due_plans()
                    .await
                    .map_err(IntoRejection::into_rejection)?;
                let mut views = plans.to_view();
                for view in &mut views {
                    view.next_scheduled_run_at = due_plans
                        .iter()
                        .find(|due_plan| due_plan.plan_id.to_view() == view.id)
                        .map(|due_plan| due_plan.due_at.timestamp());
                }
                QueryResult::Plans(views)
            }
            Query::GetHistory {
                plan_id,
                page_number,
                page_size,
            } => {
                let page = Page {
                    number: page_number,
                    size: NonZeroU32::new(page_size).ok_or(RejectionReason::ZeroPageSize)?,
                };
                let records = self
                    .ports
                    .history()
                    .list_for_plan(plan_id.into_domain(), page)
                    .await
                    .map_err(IntoRejection::into_rejection)?;
                QueryResult::History(records.to_view())
            }
            Query::ListBackupFolders { plan_id } => {
                let folders = self
                    .backup_run
                    .backup_folders(plan_id.into_domain())
                    .await
                    .map_err(IntoRejection::into_rejection)?;
                QueryResult::BackupFolders(folders.to_view())
            }
        })
    }
}
