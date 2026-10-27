//! Answers to the user's questions about configuration, history and snapshots.

use std::num::NonZeroU32;

use api::messages::{Query, QueryResult, RejectionReason};
use api::views::PreferencesView;
use domain::name::Name;

use super::Engine;
use super::conversion::{IntoDomain, IntoRejection, ToView};
use crate::ports::Ports;
use crate::ports::autostart::Autostart;
use crate::ports::history_repository::{HistoryRepository, Page};
use crate::ports::preferences_repository::PreferencesRepository;
use crate::ports::repository::Repository;

impl<P: Ports> Engine<P> {
    pub(super) async fn answer(&self, query: Query) -> QueryResult {
        self.try_answer(query)
            .await
            .unwrap_or_else(|reason| QueryResult::Failed { reason })
    }

    async fn try_answer(&self, query: Query) -> Result<QueryResult, RejectionReason> {
        let by_name = Name::case_insensitive_key;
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
            Query::GetLatestEntries { plan_id } => {
                let records = self
                    .backup_run
                    .latest_records(plan_id.into_domain())
                    .await
                    .map_err(IntoRejection::into_rejection)?;
                QueryResult::History(records.to_view())
            }
            Query::ListNewestSnapshots { plan_id } => {
                let folders = self
                    .backup_run
                    .newest_snapshots(plan_id.into_domain())
                    .await
                    .map_err(IntoRejection::into_rejection)?;
                QueryResult::NewestSnapshots(folders.to_view())
            }
            Query::ListConnectedDrives => {
                let drives = self
                    .drives
                    .connected_drives()
                    .await
                    .map_err(IntoRejection::into_rejection)?;
                QueryResult::ConnectedDrives(drives.to_view())
            }
            Query::GetPreferences => {
                let preferences = self
                    .ports
                    .preferences()
                    .load()
                    .await
                    .map_err(IntoRejection::into_rejection)?;
                // A system that can't tell is treated as not starting lazymum, the language still loads.
                let starts_with_computer = self.ports.autostart().is_enabled().unwrap_or(false);
                QueryResult::Preferences(PreferencesView {
                    starts_with_computer,
                    ..preferences.to_view()
                })
            }
            Query::GetBackupPlacesOverview => {
                let places = self
                    .backup_places
                    .overview()
                    .await
                    .map_err(IntoRejection::into_rejection)?;
                QueryResult::BackupPlacesOverview(places.to_view())
            }
            Query::ListBackupPlaces => {
                let mut places = self
                    .ports
                    .backup_places()
                    .list()
                    .await
                    .map_err(IntoRejection::into_rejection)?;
                places.sort_by_key(|place| by_name(place.name()));
                QueryResult::BackupPlaces(places.to_view())
            }
        })
    }
}
