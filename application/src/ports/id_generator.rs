//! Creation of new identifiers.

use uuid::Uuid;

/// Creates unique ids for new aggregates and history entries.
pub trait IdGenerator: Send + Sync {
    /// A new, unique UUID.
    fn new_uuid(&self) -> Uuid;
}
