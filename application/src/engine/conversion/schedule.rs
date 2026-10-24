//! Conversions of schedules, times of day and weekdays.

use std::num::NonZeroU8;

use api::messages::RejectionReason;
use api::views::{ScheduleView, TimeOfDayView, WeekdayView};
use domain::configuration::schedule::{Schedule, Weekdays};
use jiff::civil::{Time, Weekday};

use super::{IntoDomain, IntoRejection, ToView, TryIntoDomain};

impl TryIntoDomain for TimeOfDayView {
    type Domain = Time;

    fn try_into_domain(self) -> Result<Time, RejectionReason> {
        let invalid = || RejectionReason::InvalidTimeOfDay {
            hour: self.hour,
            minute: self.minute,
        };
        let hour = i8::try_from(self.hour).map_err(|_| invalid())?;
        let minute = i8::try_from(self.minute).map_err(|_| invalid())?;
        Time::new(hour, minute, 0, 0).map_err(|_| invalid())
    }
}

impl ToView for Time {
    type View = TimeOfDayView;

    fn to_view(&self) -> TimeOfDayView {
        TimeOfDayView {
            hour: u8::try_from(self.hour()).unwrap_or_default(),
            minute: u8::try_from(self.minute()).unwrap_or_default(),
        }
    }
}

impl IntoDomain for WeekdayView {
    type Domain = Weekday;

    fn into_domain(self) -> Weekday {
        match self {
            WeekdayView::Monday => Weekday::Monday,
            WeekdayView::Tuesday => Weekday::Tuesday,
            WeekdayView::Wednesday => Weekday::Wednesday,
            WeekdayView::Thursday => Weekday::Thursday,
            WeekdayView::Friday => Weekday::Friday,
            WeekdayView::Saturday => Weekday::Saturday,
            WeekdayView::Sunday => Weekday::Sunday,
        }
    }
}

impl ToView for Weekday {
    type View = WeekdayView;

    fn to_view(&self) -> WeekdayView {
        match self {
            Weekday::Monday => WeekdayView::Monday,
            Weekday::Tuesday => WeekdayView::Tuesday,
            Weekday::Wednesday => WeekdayView::Wednesday,
            Weekday::Thursday => WeekdayView::Thursday,
            Weekday::Friday => WeekdayView::Friday,
            Weekday::Saturday => WeekdayView::Saturday,
            Weekday::Sunday => WeekdayView::Sunday,
        }
    }
}

impl TryIntoDomain for ScheduleView {
    type Domain = Schedule;

    fn try_into_domain(self) -> Result<Schedule, RejectionReason> {
        Ok(match self {
            ScheduleView::Daily { time_of_day } => Schedule::Daily {
                time_of_day: time_of_day.try_into_domain()?,
            },
            ScheduleView::Weekly {
                weekdays,
                time_of_day,
            } => Schedule::Weekly {
                weekdays: Weekdays::new(weekdays.into_iter().map(IntoDomain::into_domain))
                    .map_err(IntoRejection::into_rejection)?,
                time_of_day: time_of_day.try_into_domain()?,
            },
            ScheduleView::EveryNumberOfHours { hours } => Schedule::EveryNumberOfHours {
                hours: NonZeroU8::new(hours).ok_or(RejectionReason::ZeroHourInterval)?,
            },
        })
    }
}

impl ToView for Schedule {
    type View = ScheduleView;

    fn to_view(&self) -> ScheduleView {
        match self {
            Schedule::Daily { time_of_day } => ScheduleView::Daily {
                time_of_day: time_of_day.to_view(),
            },
            Schedule::Weekly {
                weekdays,
                time_of_day,
            } => ScheduleView::Weekly {
                weekdays: weekdays.iter().map(|weekday| weekday.to_view()).collect(),
                time_of_day: time_of_day.to_view(),
            },
            Schedule::EveryNumberOfHours { hours } => {
                ScheduleView::EveryNumberOfHours { hours: hours.get() }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU8;

    use domain::configuration::schedule::{Schedule, Weekdays};

    use jiff::civil::{Weekday, time};

    use test_case::test_case;

    use super::*;

    #[test_case(Schedule::Daily { time_of_day: time(23, 59, 0, 0) } ; "daily")]
    #[test_case(Schedule::Weekly { weekdays: Weekdays::new([Weekday::Tuesday, Weekday::Sunday]).unwrap(), time_of_day: time(6, 0, 0, 0) } ; "weekly")]
    #[test_case(Schedule::EveryNumberOfHours { hours: NonZeroU8::new(6).unwrap() } ; "every number of hours")]
    fn should_keep_a_schedule_unchanged_through_its_view(schedule: Schedule) {
        assert_eq!(schedule.to_view().try_into_domain(), Ok(schedule));
    }
}
