//! Changes the user asks for: configuration, and starting, stopping and starting over runs.

use api::messages::{Command, CommandAccepted, Event, RejectionReason};
use domain::run::execution_record::RunTrigger;

use super::Engine;
use super::conversion::{IntoDomain, IntoRejection, ToView, TryIntoDomain};
use crate::ports::Ports;
use crate::ports::autostart::Autostart;
use crate::ports::preferences_repository::PreferencesRepository;
use crate::use_cases::backup_run::RunScope;
use crate::use_cases::configuration::ConfigurationError;

impl<P: Ports> Engine<P> {
    pub(super) async fn handle_command(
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
            Command::EditPlanWithGroups { id, plan } => {
                let result = configuration
                    .edit_plan_with_groups(id.into_domain(), plan.try_into_domain()?)
                    .await;
                self.accept_done(result)
            }
            Command::UpdatePlan { id, settings } => {
                let result = configuration
                    .update_plan(id.into_domain(), settings.try_into_domain()?)
                    .await;
                self.accept_done(result)
            }
            Command::DeletePlan { id } => {
                if self.running_plans.contains_key(&id.into_domain()) {
                    return Err(RejectionReason::AlreadyRunning);
                }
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
                self.start_run(
                    plan_id.into_domain(),
                    RunTrigger::Manual,
                    RunScope::AllDestinations,
                )
                .await
            }
            Command::StopRun { plan_id } => self.stop_run(plan_id.into_domain()),
            Command::DiscardUnfinishedBackup { plan_id } => {
                self.discard_unfinished_snapshots(plan_id.into_domain())
                    .await
            }
            Command::SetPreferences { preferences } => {
                // First the part the system may refuse, so a refusal leaves everything as it was.
                let autostart = self.ports.autostart();
                if autostart.is_enabled().ok() != Some(preferences.starts_with_computer) {
                    autostart
                        .set_enabled(preferences.starts_with_computer)
                        .map_err(|error| RejectionReason::AutostartFailed { message: error.0 })?;
                }
                self.ports
                    .preferences()
                    .save(&preferences.clone().into_domain())
                    .await
                    .map_err(IntoRejection::into_rejection)?;
                self.publish(Event::PreferencesChanged { preferences });
                Ok(CommandAccepted::Done)
            }
            Command::AddFolderPlace { name, path } => {
                let result = configuration
                    .add_folder_place(name.try_into_domain()?, path.try_into_domain()?)
                    .await;
                self.accept_change(result, |id| CommandAccepted::PlaceAdded(id.to_view()))
            }
            Command::RenamePlace { id, name } => {
                let result = configuration
                    .rename_place(id.into_domain(), name.try_into_domain()?)
                    .await;
                self.accept_done(result)
            }
            Command::MoveFolderPlace { id, path } => {
                let result = configuration
                    .move_folder_place(id.into_domain(), path.try_into_domain()?)
                    .await;
                self.accept_done(result)
            }
            Command::DeletePlace { id } => {
                let result = configuration.delete_place(id.into_domain()).await;
                self.accept_done(result)
            }
            Command::RegisterUsbDrive { mount_path, label } => {
                let device_id = self
                    .drives
                    .register_drive(&mount_path.try_into_domain()?, label.try_into_domain()?)
                    .await
                    .map_err(IntoRejection::into_rejection)?;
                self.publish(Event::ConfigurationChanged);
                Ok(CommandAccepted::UsbDriveRegistered(device_id.to_view()))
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
}
