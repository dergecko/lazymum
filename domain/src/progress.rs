//! Progress of a running backup and its estimated time remaining.

use jiff::{SignedDuration, Timestamp};

/// How quickly the smoothed throughput follows changes, in seconds.
const THROUGHPUT_SMOOTHING_SECONDS: f64 = 10.0;

/// A snapshot of how far a backup run is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    /// Files processed so far.
    pub files_completed: u64,
    /// Files the run processes in total.
    pub total_files: u64,
    /// Bytes copied so far.
    pub bytes_copied: u64,
    /// Bytes the run copies in total.
    pub total_bytes: u64,
    /// Share of the work done, from 0 to 100.
    pub percent_complete: f64,
    /// Rounded to whole seconds. `None` until the throughput is known.
    pub estimated_time_remaining: Option<SignedDuration>,
}

/// Turns progress samples into percent complete and a smoothed estimate of the time remaining.
#[derive(Debug, Clone)]
pub struct ProgressTracker {
    total_files: u64,
    total_bytes: u64,
    last_sample: WorkSample,
    smoothed_work_per_second: Option<f64>,
}

#[derive(Debug, Clone, Copy)]
struct WorkSample {
    work_done: u64,
    taken_at: Timestamp,
}

impl ProgressTracker {
    /// Starts tracking a run of `total_files` files and `total_bytes` bytes to copy.
    pub fn new(total_files: u64, total_bytes: u64, started_at: Timestamp) -> Self {
        Self::resuming(total_files, total_bytes, 0, 0, started_at)
    }

    /// Continues an unfinished snapshot. Work already done counts towards percent but not throughput.
    pub fn resuming(
        total_files: u64,
        total_bytes: u64,
        files_already_done: u64,
        bytes_already_done: u64,
        started_at: Timestamp,
    ) -> Self {
        let work_already_done = if total_bytes > 0 {
            bytes_already_done
        } else {
            files_already_done
        };
        Self {
            total_files,
            total_bytes,
            last_sample: WorkSample {
                work_done: work_already_done,
                taken_at: started_at,
            },
            smoothed_work_per_second: None,
        }
    }

    /// Records the current counts and returns the resulting progress.
    pub fn record(
        &mut self,
        files_completed: u64,
        bytes_copied: u64,
        current_time: Timestamp,
    ) -> Progress {
        // Bytes measure the work best. Runs that only link files have no bytes to copy.
        let (work_done, total_work) = if self.total_bytes > 0 {
            (bytes_copied, self.total_bytes)
        } else {
            (files_completed, self.total_files)
        };
        self.update_throughput(work_done, current_time);

        let percent_complete = if total_work == 0 {
            100.0
        } else {
            work_done.min(total_work) as f64 / total_work as f64 * 100.0
        };
        Progress {
            files_completed,
            total_files: self.total_files,
            bytes_copied,
            total_bytes: self.total_bytes,
            percent_complete,
            estimated_time_remaining: self
                .estimate_time_remaining(total_work.saturating_sub(work_done)),
        }
    }

    fn update_throughput(&mut self, work_done: u64, current_time: Timestamp) {
        let last_sample = self.last_sample;
        let elapsed_seconds = current_time
            .duration_since(last_sample.taken_at)
            .as_secs_f64();
        if elapsed_seconds <= 0.0 {
            return;
        }
        let current_work_per_second =
            work_done.saturating_sub(last_sample.work_done) as f64 / elapsed_seconds;
        // Weighting by elapsed time keeps the smoothing independent of how often samples arrive.
        let weight_of_current = 1.0 - (-elapsed_seconds / THROUGHPUT_SMOOTHING_SECONDS).exp();
        self.smoothed_work_per_second = Some(match self.smoothed_work_per_second {
            None => current_work_per_second,
            Some(smoothed) => {
                weight_of_current * current_work_per_second + (1.0 - weight_of_current) * smoothed
            }
        });
        self.last_sample = WorkSample {
            work_done,
            taken_at: current_time,
        };
    }

    fn estimate_time_remaining(&self, remaining_work: u64) -> Option<SignedDuration> {
        if remaining_work == 0 {
            return Some(SignedDuration::ZERO);
        }
        let work_per_second = self.smoothed_work_per_second.filter(|rate| *rate > 0.0)?;
        SignedDuration::try_from_secs_f64((remaining_work as f64 / work_per_second).round()).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_case::test_case;

    const MEGABYTE: u64 = 1_000_000;

    fn at_second(second: i64) -> Timestamp {
        Timestamp::from_second(1_774_692_000 + second).unwrap()
    }

    fn tracker(total_files: u64, total_bytes: u64) -> ProgressTracker {
        ProgressTracker::new(total_files, total_bytes, at_second(0))
    }

    #[test_case(10, 100 * MEGABYTE, 0, 0, 0.0 ; "nothing done yet")]
    #[test_case(10, 100 * MEGABYTE, 2, 50 * MEGABYTE, 50.0 ; "half of the bytes copied")]
    #[test_case(4, 0, 3, 0, 75.0 ; "file count when nothing needs copying")]
    #[test_case(0, 0, 0, 0, 100.0 ; "complete when there is no work")]
    #[test_case(10, 100 * MEGABYTE, 10, 120 * MEGABYTE, 100.0 ; "capped at hundred when files grew during the run")]
    fn should_report_percent_complete(
        total_files: u64,
        total_bytes: u64,
        files_completed: u64,
        bytes_copied: u64,
        expected_percent: f64,
    ) {
        let progress =
            tracker(total_files, total_bytes).record(files_completed, bytes_copied, at_second(5));

        assert_eq!(progress.percent_complete, expected_percent);
    }

    #[test]
    fn should_have_no_estimate_before_any_time_has_passed() {
        let progress = tracker(10, 100 * MEGABYTE).record(0, 0, at_second(0));

        assert_eq!(progress.estimated_time_remaining, None);
    }

    #[test]
    fn should_estimate_remaining_time_from_steady_throughput() {
        let mut tracker = tracker(10, 100 * MEGABYTE);

        let mut progress = tracker.record(0, 0, at_second(0));
        for second in 1..=3 {
            progress = tracker.record(0, second as u64 * 10 * MEGABYTE, at_second(second));
        }

        assert_eq!(
            progress.estimated_time_remaining,
            Some(SignedDuration::from_secs(7))
        );
    }

    #[test]
    fn should_smooth_a_sudden_burst_of_throughput() {
        let mut tracker = tracker(10, 1000 * MEGABYTE);
        for second in 0..=10 {
            tracker.record(0, second as u64 * 10 * MEGABYTE, at_second(second));
        }

        let progress = tracker.record(0, 200 * MEGABYTE, at_second(11));

        // 800 MB remain: 8 s at the burst rate, 80 s at the steady rate.
        let estimate = progress.estimated_time_remaining.unwrap();
        assert!(
            estimate > SignedDuration::from_secs(20),
            "estimate {estimate:?} follows the burst too closely"
        );
        assert!(
            estimate < SignedDuration::from_secs(80),
            "estimate {estimate:?} ignores the burst"
        );
    }

    #[test]
    fn should_estimate_zero_when_all_work_is_done() {
        let mut tracker = tracker(1, 10 * MEGABYTE);
        tracker.record(0, 0, at_second(0));

        let progress = tracker.record(1, 10 * MEGABYTE, at_second(2));

        assert_eq!(
            progress.estimated_time_remaining,
            Some(SignedDuration::ZERO)
        );
    }

    #[test]
    fn should_ignore_samples_that_go_back_in_time() {
        let mut tracker = tracker(10, 100 * MEGABYTE);
        tracker.record(0, 0, at_second(0));
        tracker.record(0, 10 * MEGABYTE, at_second(1));

        let progress = tracker.record(0, 20 * MEGABYTE, at_second(1));

        assert_eq!(
            progress.estimated_time_remaining,
            Some(SignedDuration::from_secs(8))
        );
    }

    #[test]
    fn should_continue_percent_from_work_already_done() {
        let mut tracker =
            ProgressTracker::resuming(10, 100 * MEGABYTE, 4, 50 * MEGABYTE, at_second(0));

        let progress = tracker.record(4, 50 * MEGABYTE, at_second(0));

        assert_eq!(progress.percent_complete, 50.0);
    }

    #[test]
    fn should_not_count_work_already_done_as_throughput() {
        let mut tracker =
            ProgressTracker::resuming(10, 100 * MEGABYTE, 4, 50 * MEGABYTE, at_second(0));

        let progress = tracker.record(5, 60 * MEGABYTE, at_second(1));

        assert_eq!(
            progress.estimated_time_remaining,
            Some(SignedDuration::from_secs(4))
        );
    }

    #[test]
    fn should_resume_by_file_count_when_nothing_needs_copying() {
        let mut tracker = ProgressTracker::resuming(4, 0, 2, 0, at_second(0));

        let progress = tracker.record(3, 0, at_second(1));

        assert_eq!(progress.percent_complete, 75.0);
        assert_eq!(
            progress.estimated_time_remaining,
            Some(SignedDuration::from_secs(1))
        );
    }

    #[test]
    fn should_pass_counts_through_unchanged() {
        let progress = tracker(10, 100 * MEGABYTE).record(3, 30 * MEGABYTE, at_second(1));

        assert_eq!(
            (
                progress.files_completed,
                progress.total_files,
                progress.bytes_copied,
                progress.total_bytes
            ),
            (3, 10, 30 * MEGABYTE, 100 * MEGABYTE)
        );
    }
}
