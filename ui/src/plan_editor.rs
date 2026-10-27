//! Changing a plan on one page: its folders, destinations and the backup places are loaded, then filled into the form.

use api::ids::BackupPlanId;
use api::views::{BackupPlaceView, DestinationGroupView, PlanSettingsView, SourceGroupView};

use crate::localization::Localization;
use crate::wizard::Wizard;

/// The plan being edited.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanEditor {
    /// The plan being changed.
    pub plan_id: BackupPlanId,
    /// The plan's name before editing, for the heading.
    pub plan_name: String,
    /// Names of the other plans that share the folder or destination list, which change with it.
    pub shared_with: Vec<String>,
    /// What the user changes, once the folders, destinations and places arrived.
    pub form: Option<Wizard>,
    /// The changes are sent and the editor waits for the engine.
    pub is_saving: bool,
    /// The user clicked Delete and is asked whether they mean it.
    pub is_confirming_deletion: bool,
    /// The plan is to be deleted and the editor waits for the engine.
    pub is_deleting: bool,
    settings: PlanSettingsView,
    source_groups: Option<Vec<SourceGroupView>>,
    destination_groups: Option<Vec<DestinationGroupView>>,
    places: Option<Vec<BackupPlaceView>>,
}

impl PlanEditor {
    /// An editor waiting for the plan's folders, destinations and the backup places.
    pub fn new(
        plan_id: BackupPlanId,
        settings: PlanSettingsView,
        shared_with: Vec<String>,
    ) -> Self {
        Self {
            plan_id,
            plan_name: settings.name.clone(),
            shared_with,
            form: None,
            is_saving: false,
            is_confirming_deletion: false,
            is_deleting: false,
            settings,
            source_groups: None,
            destination_groups: None,
            places: None,
        }
    }

    /// Takes in the folder lists and fills the form if everything arrived.
    pub fn receive_source_groups(
        &mut self,
        groups: Vec<SourceGroupView>,
        localization: &Localization,
    ) {
        self.source_groups = Some(groups);
        self.fill_form(localization);
    }

    /// Takes in the destination lists and fills the form if everything arrived.
    pub fn receive_destination_groups(
        &mut self,
        groups: Vec<DestinationGroupView>,
        localization: &Localization,
    ) {
        self.destination_groups = Some(groups);
        self.fill_form(localization);
    }

    /// Takes in the backup places and fills the form if everything arrived.
    pub fn receive_places(&mut self, places: Vec<BackupPlaceView>, localization: &Localization) {
        self.places = Some(places);
        self.fill_form(localization);
    }

    /// Whether the form is complete and not already on its way.
    pub fn can_save(&self) -> bool {
        !self.is_saving && !self.is_deleting && self.form.as_ref().is_some_and(Wizard::is_complete)
    }

    fn fill_form(&mut self, localization: &Localization) {
        let (Some(source_groups), Some(destination_groups), Some(places)) =
            (&self.source_groups, &self.destination_groups, &self.places)
        else {
            return;
        };
        let source_folders = source_groups
            .iter()
            .find(|group| group.id == self.settings.source_group_id)
            .map(|group| group.source_folders.as_slice())
            .unwrap_or_default();
        let destinations = destination_groups
            .iter()
            .find(|group| group.id == self.settings.destination_group_id)
            .map(|group| group.destinations.as_slice())
            .unwrap_or_default();
        self.form = Some(Wizard::from_plan(
            &self.settings,
            source_folders,
            destinations,
            places.clone(),
            localization,
        ));
    }
}
