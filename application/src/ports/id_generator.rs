//! Creation of new identifiers.

use uuid::Uuid;

/// Creates unique ids for new aggregates and history entries.
pub trait IdGenerator: Send + Sync {
    /// A new, unique UUID.
    fn new_uuid(&self) -> Uuid;

    /// A new, unique id of any kind.
    fn new_id<T: From<Uuid>>(&self) -> T
    where
        Self: Sized,
    {
        T::from(self.new_uuid())
    }
}
