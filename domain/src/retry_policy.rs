//! Retry timing for operations that may succeed later, e.g. reading a USB drive that is still mounting.

use std::num::NonZeroU32;
use std::time::Duration;

/// Exponential backoff between retries, capped at a maximum delay.
#[derive(Debug, Clone, PartialEq)]
pub struct RetryPolicy {
    maximum_attempts: NonZeroU32,
    initial_delay: Duration,
    backoff_multiplier: f64,
    maximum_delay: Duration,
}

/// Reasons a [`RetryPolicy`] can't be created.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum RetryPolicyError {
    /// The multiplier is below 1, NaN or infinite.
    #[error("backoff multiplier must be a finite number of at least 1, got {0}")]
    InvalidBackoffMultiplier(f64),
    /// The first delay would already exceed the cap.
    #[error("initial delay {initial_delay:?} is longer than maximum delay {maximum_delay:?}")]
    InitialDelayExceedsMaximumDelay {
        /// Requested delay before the first retry.
        initial_delay: Duration,
        /// Requested cap for all delays.
        maximum_delay: Duration,
    },
}

impl RetryPolicy {
    /// Creates a policy. `maximum_attempts` includes the first attempt.
    pub fn new(
        maximum_attempts: NonZeroU32,
        initial_delay: Duration,
        backoff_multiplier: f64,
        maximum_delay: Duration,
    ) -> Result<Self, RetryPolicyError> {
        if !backoff_multiplier.is_finite() || backoff_multiplier < 1.0 {
            return Err(RetryPolicyError::InvalidBackoffMultiplier(
                backoff_multiplier,
            ));
        }
        if initial_delay > maximum_delay {
            return Err(RetryPolicyError::InitialDelayExceedsMaximumDelay {
                initial_delay,
                maximum_delay,
            });
        }
        Ok(Self {
            maximum_attempts,
            initial_delay,
            backoff_multiplier,
            maximum_delay,
        })
    }

    /// Delays before each retry. The first attempt is immediate, so this yields `maximum_attempts - 1` items.
    pub fn retry_delays(&self) -> impl Iterator<Item = Duration> {
        let retry_count = self.maximum_attempts.get() as usize - 1;
        std::iter::successors(Some(self.initial_delay), |previous_delay| {
            Some(self.next_delay(*previous_delay))
        })
        .take(retry_count)
    }

    fn next_delay(&self, previous_delay: Duration) -> Duration {
        // Falls back to the maximum when the product no longer fits into a Duration.
        Duration::try_from_secs_f64(previous_delay.as_secs_f64() * self.backoff_multiplier)
            .unwrap_or(self.maximum_delay)
            .min(self.maximum_delay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_case::test_case;

    fn attempts(count: u32) -> NonZeroU32 {
        NonZeroU32::new(count).unwrap()
    }

    fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    #[test_case(1, 1, 2.0, 10, &[] ; "no retry when only one attempt is allowed")]
    #[test_case(2, 3, 2.0, 10, &[3] ; "initial delay before first retry")]
    #[test_case(4, 1, 2.0, 60, &[1, 2, 4] ; "delay multiplied for each further retry")]
    #[test_case(5, 2, 3.0, 10, &[2, 6, 10, 10] ; "delay capped at maximum delay")]
    #[test_case(3, 5, 1.0, 10, &[5, 5] ; "constant delay when multiplier is one")]
    fn should_wait_expected_delays_between_retries(
        maximum_attempts: u32,
        initial_delay_seconds: u64,
        backoff_multiplier: f64,
        maximum_delay_seconds: u64,
        expected_delay_seconds: &[u64],
    ) {
        let policy = RetryPolicy::new(
            attempts(maximum_attempts),
            seconds(initial_delay_seconds),
            backoff_multiplier,
            seconds(maximum_delay_seconds),
        )
        .unwrap();

        let expected_delays: Vec<_> = expected_delay_seconds
            .iter()
            .copied()
            .map(seconds)
            .collect();
        assert_eq!(policy.retry_delays().collect::<Vec<_>>(), expected_delays);
    }

    #[test]
    fn should_not_overflow_when_maximum_delay_is_huge() {
        let policy = RetryPolicy::new(attempts(200), seconds(1), 10.0, Duration::MAX).unwrap();

        assert_eq!(policy.retry_delays().last(), Some(Duration::MAX));
    }

    #[test_case(0.5 ; "below one")]
    #[test_case(f64::NAN ; "not a number")]
    #[test_case(f64::INFINITY ; "infinite")]
    fn should_reject_invalid_backoff_multiplier(backoff_multiplier: f64) {
        let result = RetryPolicy::new(attempts(3), seconds(1), backoff_multiplier, seconds(10));

        assert!(matches!(
            result,
            Err(RetryPolicyError::InvalidBackoffMultiplier(_))
        ));
    }

    #[test]
    fn should_reject_initial_delay_longer_than_maximum_delay() {
        let result = RetryPolicy::new(attempts(3), seconds(20), 2.0, seconds(10));

        assert_eq!(
            result,
            Err(RetryPolicyError::InitialDelayExceedsMaximumDelay {
                initial_delay: seconds(20),
                maximum_delay: seconds(10),
            })
        );
    }
}
