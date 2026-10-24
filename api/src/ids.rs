//! Identifiers as they travel between user interface and engine.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! define_id {
    ($(#[$documentation:meta])* $name:ident) => {
        $(#[$documentation])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub Uuid);
    };
}

define_id!(
    /// Identifies a source group.
    SourceGroupId
);
define_id!(
    /// Identifies a destination group.
    DestinationGroupId
);
define_id!(
    /// Identifies a backup plan.
    BackupPlanId
);
define_id!(
    /// Identifies a registered USB drive.
    DeviceId
);
define_id!(
    /// Identifies one entry of the backup history.
    ExecutionRecordId
);
