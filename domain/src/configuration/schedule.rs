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

    /// The weekdays in the set, Monday first.
    pub fn iter(&self) -> impl Iterator<Item = Weekday> {
        let set = *self;
        [
            Weekday::Monday,
            Weekday::Tuesday,
            Weekday::Wednesday,
            Weekday::Thursday,
            Weekday::Friday,
            Weekday::Saturday,
            Weekday::Sunday,
        ]
        .into_iter()
        .filter(move |weekday| set.contains(*weekday))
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
    use test_case::test_case;

    fn zoned(text: &str) -> Zoned {
        text.parse().unwrap()
    }

    fn next_after(schedule: Schedule, reference: &str) -> Option<Zoned> {
        schedule.next_occurrence_after(&zoned(reference))
    }

    // 2026-03-28 is a Saturday. Berlin springs forward on Sunday 2026-03-29 (02:00 → 03:00)
    // and falls back on Sunday 2026-10-25 (03:00 → 02:00).

    #[test_case((14, 0), "2026-03-28T10:00[Europe/Berlin]", "2026-03-28T14:00[Europe/Berlin]" ; "later today when time is not reached yet")]
    #[test_case((8, 0), "2026-03-27T10:00[Europe/Berlin]", "2026-03-28T08:00[Europe/Berlin]" ; "tomorrow when time has passed")]
    #[test_case((8, 0), "2026-03-27T08:00[Europe/Berlin]", "2026-03-28T08:00[Europe/Berlin]" ; "tomorrow when reference is exactly the run time")]
    #[test_case((8, 0), "2026-03-28T09:00[Europe/Berlin]", "2026-03-29T08:00+02:00[Europe/Berlin]" ; "same local time after daylight saving change")]
    #[test_case((2, 30), "2026-03-29T00:00[Europe/Berlin]", "2026-03-29T03:30+02:00[Europe/Berlin]" ; "shifted by the gap when time does not exist on spring forward day")]
    #[test_case((2, 30), "2026-10-25T00:00[Europe/Berlin]", "2026-10-25T02:30+02:00[Europe/Berlin]" ; "first occurrence when time repeats on fall back day")]
    #[test_case((2, 30), "2026-10-25T02:30+02:00[Europe/Berlin]", "2026-10-26T02:30+01:00[Europe/Berlin]" ; "only once when time repeats on fall back day")]
    fn should_run_daily_at_next_local_time(
        (hour, minute): (i8, i8),
        reference: &str,
        expected: &str,
    ) {
        let schedule = Schedule::Daily {
            time_of_day: time(hour, minute, 0, 0),
        };

        assert_eq!(next_after(schedule, reference), Some(zoned(expected)));
    }

    #[test_case(&[Weekday::Wednesday], "2026-03-28T08:00[Europe/Berlin]", "2026-04-01T09:00[Europe/Berlin]" ; "on next selected weekday")]
    #[test_case(&[Weekday::Monday, Weekday::Saturday], "2026-03-28T08:00[Europe/Berlin]", "2026-03-28T09:00[Europe/Berlin]" ; "today when today is selected and time is not reached yet")]
    #[test_case(&[Weekday::Saturday], "2026-03-28T10:00[Europe/Berlin]", "2026-04-04T09:00[Europe/Berlin]" ; "next week when today is the only selected weekday and time has passed")]
    #[test_case(&[Weekday::Friday], "2026-03-28T08:00[Europe/Berlin]", "2026-04-03T09:00[Europe/Berlin]" ; "next week when the only selected weekday has passed")]
    fn should_run_weekly_on_next_selected_weekday(
        weekdays: &[Weekday],
        reference: &str,
        expected: &str,
    ) {
        let schedule = Schedule::Weekly {
            weekdays: Weekdays::new(weekdays.iter().copied()).unwrap(),
            time_of_day: time(9, 0, 0, 0),
        };

        assert_eq!(next_after(schedule, reference), Some(zoned(expected)));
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
    fn should_list_the_weekdays_monday_first() {
        let weekdays =
            Weekdays::new([Weekday::Sunday, Weekday::Wednesday, Weekday::Monday]).unwrap();

        assert_eq!(
            weekdays.iter().collect::<Vec<_>>(),
            vec![Weekday::Monday, Weekday::Wednesday, Weekday::Sunday]
        );
    }

    #[test_case(6, "2026-03-28T10:15[Europe/Berlin]", "2026-03-28T16:15[Europe/Berlin]" ; "the given hours after reference")]
    #[test_case(2, "2026-03-29T01:00[Europe/Berlin]", "2026-03-29T04:00+02:00[Europe/Berlin]" ; "real elapsed hours across spring forward")]
    fn should_run_interval_after_real_elapsed_hours(hours: u8, reference: &str, expected: &str) {
        let schedule = Schedule::EveryNumberOfHours {
            hours: NonZeroU8::new(hours).unwrap(),
        };

        assert_eq!(next_after(schedule, reference), Some(zoned(expected)));
    }
}
