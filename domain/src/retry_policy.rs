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

    fn attempts(count: u32) -> NonZeroU32 {
        NonZeroU32::new(count).unwrap()
    }

    fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    #[test]
    fn should_not_retry_when_only_one_attempt_is_allowed() {
        let policy = RetryPolicy::new(attempts(1), seconds(1), 2.0, seconds(10)).unwrap();

        assert_eq!(policy.retry_delays().count(), 0);
    }

    #[test]
    fn should_wait_initial_delay_before_first_retry() {
        let policy = RetryPolicy::new(attempts(2), seconds(3), 2.0, seconds(10)).unwrap();

        assert_eq!(policy.retry_delays().collect::<Vec<_>>(), vec![seconds(3)]);
    }

    #[test]
    fn should_multiply_delay_for_each_further_retry() {
        let policy = RetryPolicy::new(attempts(4), seconds(1), 2.0, seconds(60)).unwrap();

        assert_eq!(
            policy.retry_delays().collect::<Vec<_>>(),
            vec![seconds(1), seconds(2), seconds(4)]
        );
    }

    #[test]
    fn should_cap_delay_at_maximum_delay() {
        let policy = RetryPolicy::new(attempts(5), seconds(2), 3.0, seconds(10)).unwrap();

        assert_eq!(
            policy.retry_delays().collect::<Vec<_>>(),
            vec![seconds(2), seconds(6), seconds(10), seconds(10)]
        );
    }

    #[test]
    fn should_keep_constant_delay_when_multiplier_is_one() {
        let policy = RetryPolicy::new(attempts(3), seconds(5), 1.0, seconds(10)).unwrap();

        assert_eq!(
            policy.retry_delays().collect::<Vec<_>>(),
            vec![seconds(5), seconds(5)]
        );
    }

    #[test]
    fn should_not_overflow_when_maximum_delay_is_huge() {
        let policy = RetryPolicy::new(attempts(200), seconds(1), 10.0, Duration::MAX).unwrap();

        assert_eq!(policy.retry_delays().last(), Some(Duration::MAX));
    }

    #[test]
    fn should_reject_backoff_multiplier_below_one() {
        let result = RetryPolicy::new(attempts(3), seconds(1), 0.5, seconds(10));

        assert_eq!(result, Err(RetryPolicyError::InvalidBackoffMultiplier(0.5)));
    }

    #[test]
    fn should_reject_backoff_multiplier_that_is_not_a_finite_number() {
        for multiplier in [f64::NAN, f64::INFINITY] {
            let result = RetryPolicy::new(attempts(3), seconds(1), multiplier, seconds(10));

            assert!(matches!(
                result,
                Err(RetryPolicyError::InvalidBackoffMultiplier(_))
            ));
        }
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
