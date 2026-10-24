//! When a backup plan runs automatically.

use std::num::NonZeroU8;

use jiff::civil::{Time, Weekday};
use jiff::{SignedDuration, Zoned};

/// Recurrence of a backup plan, evaluated in the user's local time zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Schedule {
    /// Every day at the given local time.
    Daily {
        /// Local time of day to run at.
        time_of_day: Time,
    },
    /// On the selected weekdays at the given local time.
    Weekly {
        /// Days of the week to run on.
        weekdays: Weekdays,
        /// Local time of day to run at.
        time_of_day: Time,
    },
    /// Every N hours of real elapsed time.
    EveryNumberOfHours {
        /// Hours between two runs.
        hours: NonZeroU8,
    },
}

/// A non-empty set of weekdays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weekdays {
    bits: u8,
}

/// Reasons a [`Schedule`] can't be created.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ScheduleError {
    /// A weekly schedule needs at least one weekday.
    #[error("a weekly schedule needs at least one weekday")]
    NoWeekdaysSelected,
}

impl Weekdays {
    /// Creates the set, failing when no weekday is given.
    pub fn new(weekdays: impl IntoIterator<Item = Weekday>) -> Result<Self, ScheduleError> {
        let bits = weekdays
            .into_iter()
            .fold(0, |bits, weekday| bits | Self::bit_of(weekday));
        if bits == 0 {
            return Err(ScheduleError::NoWeekdaysSelected);
        }
        Ok(Self { bits })
    }

    /// Whether the set contains the weekday.
    pub fn contains(&self, weekday: Weekday) -> bool {
        self.bits & Self::bit_of(weekday) != 0
    }

    fn bit_of(weekday: Weekday) -> u8 {
        1 << weekday.to_monday_zero_offset()
    }
}

impl Schedule {
    /// First run strictly after `reference`, in its time zone. `None` beyond the supported date range.
    pub fn next_occurrence_after(&self, reference: &Zoned) -> Option<Zoned> {
        match self {
            Schedule::Daily { time_of_day } => {
                next_local_time_after(reference, *time_of_day, |_| true)
            }
            Schedule::Weekly {
                weekdays,
                time_of_day,
            } => next_local_time_after(reference, *time_of_day, |weekday| {
                weekdays.contains(weekday)
            }),
            Schedule::EveryNumberOfHours { hours } => reference
                .checked_add(SignedDuration::from_hours(i64::from(hours.get())))
                .ok(),
        }
    }
}

/// Checks today and the next seven days, so every weekday is covered once.
fn next_local_time_after(
    reference: &Zoned,
    time_of_day: Time,
    is_allowed_weekday: impl Fn(Weekday) -> bool,
) -> Option<Zoned> {
    let mut date = reference.date();
    for _ in 0..=7 {
        if is_allowed_weekday(date.weekday()) {
            // "Compatible": times in a spring-forward gap move forward, repeated fall-back times take the first.
            let candidate = reference
                .time_zone()
                .to_ambiguous_zoned(date.to_datetime(time_of_day))
                .compatible()
                .ok()?;
            if candidate.timestamp() > reference.timestamp() {
                return Some(candidate);
            }
        }
        date = date.tomorrow().ok()?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::time;

    fn zoned(text: &str) -> Zoned {
        text.parse().unwrap()
    }

    fn daily_at(hour: i8, minute: i8) -> Schedule {
        Schedule::Daily {
            time_of_day: time(hour, minute, 0, 0),
        }
    }

    fn weekly_at(weekdays: &[Weekday], hour: i8, minute: i8) -> Schedule {
        Schedule::Weekly {
            weekdays: Weekdays::new(weekdays.iter().copied()).unwrap(),
            time_of_day: time(hour, minute, 0, 0),
        }
    }

    fn every_hours(hours: u8) -> Schedule {
        Schedule::EveryNumberOfHours {
            hours: NonZeroU8::new(hours).unwrap(),
        }
    }

    // 2026-03-28 is a Saturday. Berlin springs forward on Sunday 2026-03-29 (02:00 → 03:00)
    // and falls back on Sunday 2026-10-25 (03:00 → 02:00).

    #[test]
    fn should_run_daily_later_today_when_time_is_not_reached_yet() {
        let next = daily_at(14, 0).next_occurrence_after(&zoned("2026-03-28T10:00[Europe/Berlin]"));

        assert_eq!(next, Some(zoned("2026-03-28T14:00[Europe/Berlin]")));
    }

    #[test]
    fn should_run_daily_tomorrow_when_time_has_passed() {
        let next = daily_at(8, 0).next_occurrence_after(&zoned("2026-03-27T10:00[Europe/Berlin]"));

        assert_eq!(next, Some(zoned("2026-03-28T08:00[Europe/Berlin]")));
    }

    #[test]
    fn should_run_daily_tomorrow_when_reference_is_exactly_the_run_time() {
        let next = daily_at(8, 0).next_occurrence_after(&zoned("2026-03-27T08:00[Europe/Berlin]"));

        assert_eq!(next, Some(zoned("2026-03-28T08:00[Europe/Berlin]")));
    }

    #[test]
    fn should_keep_local_time_of_day_across_daylight_saving_change() {
        let next = daily_at(8, 0).next_occurrence_after(&zoned("2026-03-28T09:00[Europe/Berlin]"));

        assert_eq!(next, Some(zoned("2026-03-29T08:00+02:00[Europe/Berlin]")));
    }

    #[test]
    fn should_shift_daily_run_by_the_gap_when_time_does_not_exist_on_spring_forward_day() {
        let next = daily_at(2, 30).next_occurrence_after(&zoned("2026-03-29T00:00[Europe/Berlin]"));

        assert_eq!(next, Some(zoned("2026-03-29T03:30+02:00[Europe/Berlin]")));
    }

    #[test]
    fn should_run_daily_at_first_occurrence_when_time_repeats_on_fall_back_day() {
        let next = daily_at(2, 30).next_occurrence_after(&zoned("2026-10-25T00:00[Europe/Berlin]"));

        assert_eq!(next, Some(zoned("2026-10-25T02:30+02:00[Europe/Berlin]")));
    }

    #[test]
    fn should_run_daily_only_once_when_time_repeats_on_fall_back_day() {
        let next =
            daily_at(2, 30).next_occurrence_after(&zoned("2026-10-25T02:30+02:00[Europe/Berlin]"));

        assert_eq!(next, Some(zoned("2026-10-26T02:30+01:00[Europe/Berlin]")));
    }

    #[test]
    fn should_run_weekly_on_next_selected_weekday() {
        let schedule = weekly_at(&[Weekday::Wednesday], 9, 0);

        let next = schedule.next_occurrence_after(&zoned("2026-03-28T10:00[Europe/Berlin]"));

        assert_eq!(next, Some(zoned("2026-04-01T09:00[Europe/Berlin]")));
    }

    #[test]
    fn should_run_weekly_today_when_today_is_selected_and_time_is_not_reached_yet() {
        let schedule = weekly_at(&[Weekday::Monday, Weekday::Saturday], 18, 0);

        let next = schedule.next_occurrence_after(&zoned("2026-03-28T10:00[Europe/Berlin]"));

        assert_eq!(next, Some(zoned("2026-03-28T18:00[Europe/Berlin]")));
    }

    #[test]
    fn should_run_weekly_next_week_when_the_only_selected_weekday_has_passed() {
        let schedule = weekly_at(&[Weekday::Saturday], 8, 0);

        let next = schedule.next_occurrence_after(&zoned("2026-03-28T10:00[Europe/Berlin]"));

        assert_eq!(next, Some(zoned("2026-04-04T08:00[Europe/Berlin]")));
    }

    #[test]
    fn should_reject_weekly_schedule_without_weekdays() {
        assert_eq!(Weekdays::new([]), Err(ScheduleError::NoWeekdaysSelected));
    }

    #[test]
    fn should_contain_only_the_given_weekdays() {
        let weekdays = Weekdays::new([Weekday::Monday, Weekday::Sunday]).unwrap();

        assert!(weekdays.contains(Weekday::Monday));
        assert!(weekdays.contains(Weekday::Sunday));
        assert!(!weekdays.contains(Weekday::Tuesday));
    }

    #[test]
    fn should_run_interval_the_given_hours_after_reference() {
        let next = every_hours(6).next_occurrence_after(&zoned("2026-03-28T10:15[Europe/Berlin]"));

        assert_eq!(next, Some(zoned("2026-03-28T16:15[Europe/Berlin]")));
    }

    #[test]
    fn should_count_real_elapsed_hours_for_interval_across_spring_forward() {
        let next = every_hours(2).next_occurrence_after(&zoned("2026-03-29T01:00[Europe/Berlin]"));

        assert_eq!(next, Some(zoned("2026-03-29T04:00+02:00[Europe/Berlin]")));
    }
}
