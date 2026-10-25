//! Access to the current time.

use std::future::Future;

use jiff::{Timestamp, Zoned};

/// Provides the current time in the user's time zone.
pub trait Clock: Send + Sync {
    /// The current time in the user's time zone.
    fn now(&self) -> Zoned;

    /// Waits until the clock shows `wake_time` or later. Returns at once if that time has passed.
    fn sleep_until(&self, wake_time: Timestamp) -> impl Future<Output = ()> + Send;
}
