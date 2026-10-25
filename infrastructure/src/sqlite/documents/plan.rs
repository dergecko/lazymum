//! The stored form of backup plans and their schedules.

use std::num::NonZeroU8;

use domain::configuration::backup_plan::{BackupPlan, UsbTriggerMode};
use domain::configuration::retention_policy::RetentionPolicy;
use domain::configuration::schedule::{Schedule, Weekdays};
use domain::ids::{BackupPlanId, DestinationGroupId, SourceGroupId};
use domain::name::Name;
use jiff::civil::{Time, Weekday};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::Document;

#[derive(Serialize, Deserialize)]
enum WeekdayDocument {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl WeekdayDocument {
    fn from_weekday(weekday: Weekday) -> Self {
        match weekday {
            Weekday::Monday => Self::Monday,
            Weekday::Tuesday => Self::Tuesday,
            Weekday::Wednesday => Self::Wednesday,
            Weekday::Thursday => Self::Thursday,
            Weekday::Friday => Self::Friday,
            Weekday::Saturday => Self::Saturday,
            Weekday::Sunday => Self::Sunday,
        }
    }

    fn into_weekday(self) -> Weekday {
        match self {
            Self::Monday => Weekday::Monday,
            Self::Tuesday => Weekday::Tuesday,
            Self::Wednesday => Weekday::Wednesday,
            Self::Thursday => Weekday::Thursday,
            Self::Friday => Weekday::Friday,
            Self::Saturday => Weekday::Saturday,
            Self::Sunday => Weekday::Sunday,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct TimeOfDayDocument {
    hour: i8,
    minute: i8,
}

impl TimeOfDayDocument {
    fn from_time(time: Time) -> Self {
        Self {
            hour: time.hour(),
            minute: time.minute(),
        }
    }

    fn into_time(self) -> Result<Time, String> {
        Time::new(self.hour, self.minute, 0, 0).map_err(|error| error.to_string())
    }
}

#[derive(Serialize, Deserialize)]
enum ScheduleDocument {
    Daily {
        time_of_day: TimeOfDayDocument,
    },
    Weekly {
        weekdays: Vec<WeekdayDocument>,
        time_of_day: TimeOfDayDocument,
    },
    EveryNumberOfHours {
        hours: u8,
    },
}

impl ScheduleDocument {
    fn from_schedule(schedule: &Schedule) -> Self {
        match schedule {
            Schedule::Daily { time_of_day } => Self::Daily {
                time_of_day: TimeOfDayDocument::from_time(*time_of_day),
            },
            Schedule::Weekly {
                weekdays,
                time_of_day,
            } => Self::Weekly {
                weekdays: weekdays.iter().map(WeekdayDocument::from_weekday).collect(),
                time_of_day: TimeOfDayDocument::from_time(*time_of_day),
            },
            Schedule::EveryNumberOfHours { hours } => {
                Self::EveryNumberOfHours { hours: hours.get() }
            }
        }
    }

    fn into_schedule(self) -> Result<Schedule, String> {
        Ok(match self {
            Self::Daily { time_of_day } => Schedule::Daily {
                time_of_day: time_of_day.into_time()?,
            },
            Self::Weekly {
                weekdays,
                time_of_day,
            } => Schedule::Weekly {
                weekdays: Weekdays::new(weekdays.into_iter().map(WeekdayDocument::into_weekday))
                    .map_err(|error| error.to_string())?,
                time_of_day: time_of_day.into_time()?,
            },
            Self::EveryNumberOfHours { hours } => Schedule::EveryNumberOfHours {
                hours: NonZeroU8::new(hours).ok_or("zero hours between runs")?,
            },
        })
    }
}

#[derive(Serialize, Deserialize)]
pub(in crate::sqlite) struct PlanDocument {
    id: Uuid,
    name: String,
    source_group_id: Uuid,
    destination_group_id: Uuid,
    schedule: Option<ScheduleDocument>,
    versions_to_keep: u8,
    is_enabled: bool,
    /// Missing in plans stored before the mode moved from the drive to the plan.
    #[serde(default)]
    usb_trigger_mode: UsbTriggerModeDocument,
}

#[derive(Serialize, Deserialize, Default)]
enum UsbTriggerModeDocument {
    #[default]
    StartAtOnce,
    AskFirst,
}

impl Document for PlanDocument {
    type Aggregate = BackupPlan;

    fn from_aggregate(plan: &BackupPlan) -> Self {
        Self {
            id: plan.id().as_uuid(),
            name: plan.name().as_str().to_string(),
            source_group_id: plan.source_group_id().as_uuid(),
            destination_group_id: plan.destination_group_id().as_uuid(),
            schedule: plan.schedule().map(ScheduleDocument::from_schedule),
            versions_to_keep: plan.retention_policy().versions_to_keep().get(),
            is_enabled: plan.is_enabled(),
            usb_trigger_mode: match plan.usb_trigger_mode() {
                UsbTriggerMode::StartAtOnce => UsbTriggerModeDocument::StartAtOnce,
                UsbTriggerMode::AskFirst => UsbTriggerModeDocument::AskFirst,
            },
        }
    }

    fn into_aggregate(self) -> Result<BackupPlan, String> {
        let versions_to_keep =
            NonZeroU8::new(self.versions_to_keep).ok_or("zero versions to keep")?;
        let mut plan = BackupPlan::new(
            BackupPlanId::from_uuid(self.id),
            Name::new(&self.name).map_err(|error| error.to_string())?,
            SourceGroupId::from_uuid(self.source_group_id),
            DestinationGroupId::from_uuid(self.destination_group_id),
            self.schedule
                .map(ScheduleDocument::into_schedule)
                .transpose()?,
            RetentionPolicy::new(versions_to_keep),
        );
        if !self.is_enabled {
            plan.disable();
        }
        plan.change_usb_trigger_mode(match self.usb_trigger_mode {
            UsbTriggerModeDocument::StartAtOnce => UsbTriggerMode::StartAtOnce,
            UsbTriggerModeDocument::AskFirst => UsbTriggerMode::AskFirst,
        });
        Ok(plan)
    }
}
