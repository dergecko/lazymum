//! The operating system's clock and random ids.

use application::ports::clock::Clock;
use application::ports::id_generator::IdGenerator;
use jiff::Zoned;
use uuid::Uuid;

/// [`Clock`] showing the computer's time in the user's time zone.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Zoned {
        Zoned::now()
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

    #[test]
    fn should_create_a_different_id_each_time() {
        assert_ne!(UuidGenerator.new_uuid(), UuidGenerator.new_uuid());
    }
}
