//! The operating system's clock and random ids.

use std::time::Duration;

use application::ports::clock::Clock;
use application::ports::id_generator::IdGenerator;
use jiff::{SignedDuration, Timestamp, Zoned};
use uuid::Uuid;

/// Longest single wait, so a computer waking from sleep or a changed clock is noticed within a minute.
const LONGEST_WAIT: Duration = Duration::from_secs(60);

/// [`Clock`] showing the computer's time in the user's time zone.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Zoned {
        Zoned::now()
    }

    async fn sleep_until(&self, wake_time: Timestamp) {
        loop {
            let remaining = wake_time.duration_since(Timestamp::now());
            if remaining <= SignedDuration::ZERO {
                return;
            }
            tokio::time::sleep(remaining.unsigned_abs().min(LONGEST_WAIT)).await;
        }
    }
}

/// [`IdGenerator`] creating random version 4 UUIDs.
#[derive(Debug, Clone, Copy, Default)]
pub struct UuidGenerator;

impl IdGenerator for UuidGenerator {
    fn new_uuid(&self) -> Uuid {
        Uuid::new_v4()
    }
}

#[cfg(test)]
mod tests {
    use jiff::tz::TimeZone;
    use jiff::{SignedDuration, Timestamp};

    use super::*;

    #[test]
    fn should_tell_the_current_time_in_the_users_time_zone() {
        let now = SystemClock.now();

        assert_eq!(now.time_zone(), &TimeZone::system());
        assert!(
            now.timestamp().duration_since(Timestamp::now()).abs() < SignedDuration::from_secs(5)
        );
    }

    #[tokio::test]
    async fn should_sleep_until_the_wake_time() {
        let wake_time = Timestamp::now() + SignedDuration::from_millis(50);

        SystemClock.sleep_until(wake_time).await;

        assert!(Timestamp::now() >= wake_time);
    }

    #[test]
    fn should_create_a_different_id_each_time() {
        assert_ne!(UuidGenerator.new_uuid(), UuidGenerator.new_uuid());
    }
}
