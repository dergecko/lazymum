//! A clock that only moves when the test says so.

use std::sync::Mutex;

use jiff::{SignedDuration, Zoned};

use crate::ports::clock::Clock;

/// A [`Clock`] showing a time set by the test.
#[derive(Debug)]
pub struct FixedClock {
    now: Mutex<Zoned>,
}

impl FixedClock {
    /// Starts at `now`.
    pub fn new(now: Zoned) -> Self {
        Self {
            now: Mutex::new(now),
        }
    }

    /// Jumps to `now`.
    pub fn set(&self, now: Zoned) {
        *self.now.lock().unwrap() = now;
    }

    /// Moves forward by `duration` of real elapsed time.
    pub fn advance(&self, duration: SignedDuration) {
        let mut now = self.now.lock().unwrap();
        *now = now
            .checked_add(duration)
            .expect("time stays within jiff's range");
    }
}

impl Clock for FixedClock {
    fn now(&self) -> Zoned {
        self.now.lock().unwrap().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zoned(text: &str) -> Zoned {
        text.parse().unwrap()
    }

    #[test]
    fn should_show_the_time_it_was_created_with() {
        let clock = FixedClock::new(zoned("2026-03-28T10:00[Europe/Berlin]"));

        assert_eq!(clock.now(), zoned("2026-03-28T10:00[Europe/Berlin]"));
    }

    #[test]
    fn should_jump_to_a_new_time() {
        let clock = FixedClock::new(zoned("2026-03-28T10:00[Europe/Berlin]"));

        clock.set(zoned("2026-04-01T08:00[Europe/Berlin]"));

        assert_eq!(clock.now(), zoned("2026-04-01T08:00[Europe/Berlin]"));
    }

    #[test]
    fn should_advance_by_real_elapsed_time_in_its_time_zone() {
        let clock = FixedClock::new(zoned("2026-03-29T01:30[Europe/Berlin]"));

        clock.advance(SignedDuration::from_hours(1));

        assert_eq!(clock.now(), zoned("2026-03-29T03:30+02:00[Europe/Berlin]"));
    }
}
