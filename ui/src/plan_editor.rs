//! Changing a plan on one page: the backup places are loaded, then the plan is filled into the form.

use api::ids::BackupPlanId;
use api::views::{BackupPlaceView, PlanSettingsView};

use crate::localization::Localization;
use crate::wizard::Wizard;

/// The plan being edited.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanEditor {
    /// The plan being changed.
    pub plan_id: BackupPlanId,
    /// The plan's name before editing, for the heading.
    pub plan_name: String,
    /// What the user changes, once the places arrived.
    pub form: Option<Wizard>,
    /// The changes are sent and the editor waits for the engine.
    pub is_saving: bool,
    /// The user clicked Delete and is asked whether they mean it.
    pub is_confirming_deletion: bool,
    /// The plan is to be deleted and the editor waits for the engine.
    pub is_deleting: bool,
    settings: PlanSettingsView,
}

impl PlanEditor {
    /// An editor waiting for the backup places.
    pub fn new(plan_id: BackupPlanId, settings: PlanSettingsView) -> Self {
        Self {
            plan_id,
            plan_name: settings.name.clone(),
            form: None,
            is_saving: false,
            is_confirming_deletion: false,
            is_deleting: false,
            settings,
        }
    }

    /// Takes in the backup places and fills the form with the plan.
    pub fn receive_places(&mut self, places: Vec<BackupPlaceView>, localization: &Localization) {
        self.form = Some(Wizard::from_plan(&self.settings, places, localization));
    }

    /// Whether the form is complete and not already on its way.
    pub fn can_save(&self) -> bool {
        !self.is_saving && !self.is_deleting && self.form.as_ref().is_some_and(Wizard::is_complete)
    }
}
