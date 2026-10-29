//! The marker in a plan folder: which plan it belongs to and what a new computer needs to set it up.

use crate::configuration::retention_policy::RetentionPolicy;
use crate::ids::BackupPlanId;
use crate::name::Name;

/// Contents of a plan folder's marker file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanMarker {
    /// The plan whose snapshots are in the folder.
    pub plan_id: BackupPlanId,
    /// The plan's name, suggested when the plan is set up on another computer.
    pub plan_name: Option<Name>,
    /// How many versions the plan keeps, suggested like the name.
    pub retention_policy: Option<RetentionPolicy>,
}
