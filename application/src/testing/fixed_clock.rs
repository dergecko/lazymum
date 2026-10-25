//! A clock that only moves when the test says so.

use std::future::Future;

use jiff::{SignedDuration, Timestamp, Zoned};
use tokio::sync::watch;

use crate::ports::clock::Clock;

/// A [`Clock`] showing a time set by the test. Sleepers wake when the test moves it far enough.
#[derive(Debug)]
pub struct FixedClock {
    now: watch::Sender<Zoned>,
}

impl FixedClock {
    /// Starts at `now`.
    pub fn new(now: Zoned) -> Self {
        Self {
            now: watch::Sender::new(now),
        }
    }

    /// Jumps to `now`.
    pub fn set(&self, now: Zoned) {
        self.now.send_replace(now);
    }

    /// Moves forward by `duration` of real elapsed time.
    pub fn advance(&self, duration: SignedDuration) {
        self.now.send_modify(|now| {
            *now = now
                .checked_add(duration)
                .expect("time stays within jiff's range");
        });
    }
}

impl Clock for FixedClock {
    fn now(&self) -> Zoned {
        self.now.borrow().clone()
    }

    fn sleep_until(&self, wake_time: Timestamp) -> impl Future<Output = ()> + Send {
        let mut receiver = self.now.subscribe();
        async move {
            // The clock going away only means the test is over.
            let _ = receiver.wait_for(|now| now.timestamp() >= wake_time).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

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

    #[tokio::test]
    async fn should_wake_a_sleeper_once_the_test_moves_past_the_wake_time() {
        let clock = Arc::new(FixedClock::new(zoned("2026-03-28T10:00[Europe/Berlin]")));
        let wake_time = zoned("2026-03-28T12:00[Europe/Berlin]").timestamp();
        let sleeper = tokio::spawn({
            let clock = Arc::clone(&clock);
            async move { clock.sleep_until(wake_time).await }
        });

        clock.advance(SignedDuration::from_hours(1));
        tokio::task::yield_now().await;
        assert!(!sleeper.is_finished(), "an hour early it keeps sleeping");

        clock.advance(SignedDuration::from_hours(1));
        tokio::time::timeout(std::time::Duration::from_secs(5), sleeper)
            .await
            .expect("the sleeper wakes")
            .unwrap();
    }

    #[tokio::test]
    async fn should_not_sleep_when_the_wake_time_has_passed() {
        let clock = FixedClock::new(zoned("2026-03-28T10:00[Europe/Berlin]"));

        clock
            .sleep_until(zoned("2026-03-28T09:00[Europe/Berlin]").timestamp())
            .await;
    }

    #[test]
    fn should_advance_by_real_elapsed_time_in_its_time_zone() {
        let clock = FixedClock::new(zoned("2026-03-29T01:30[Europe/Berlin]"));

        clock.advance(SignedDuration::from_hours(1));

        assert_eq!(clock.now(), zoned("2026-03-29T03:30+02:00[Europe/Berlin]"));
    }
}
