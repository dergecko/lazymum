//! Access to the current time.

use jiff::Zoned;

/// Provides the current time in the user's time zone.
pub trait Clock: Send + Sync {
    /// The current time in the user's time zone.
    fn now(&self) -> Zoned;
}
