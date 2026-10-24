//! The JSON documents the database stores, one type per aggregate.
//!
//! The layers never share types, so these mirror the domain and are read back through its constructors.

use std::num::NonZeroU8;
use std::path::PathBuf;

use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_plan::BackupPlan;
use domain::configuration::destination_group::{Destination, DestinationGroup};
use domain::configuration::retention_policy::RetentionPolicy;
use domain::configuration::schedule::{Schedule, Weekdays};
use domain::configuration::source_group::SourceGroup;
use domain::configuration::usb_device::{UsbDevice, UsbTriggerMode};
use domain::ids::{BackupPlanId, DestinationGroupId, DeviceId, SourceGroupId};
use domain::name::Name;
use domain::relative_path::RelativePath;
use jiff::civil::{Time, Weekday};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// An aggregate's stored form.
pub(super) trait Document: Serialize + DeserializeOwned {
    type Aggregate;

    fn from_aggregate(aggregate: &Self::Aggregate) -> Self;

    /// Fails with a message when the stored data breaks a domain rule, i.e. is corrupt.
    fn into_aggregate(self) -> Result<Self::Aggregate, String>;
}

#[derive(Serialize, Deserialize)]
pub(super) struct SourceGroupDocument {
    id: Uuid,
    name: String,
    source_folders: Vec<PathBuf>,
}

impl Document for SourceGroupDocument {
    type Aggregate = SourceGroup;

    fn from_aggregate(group: &SourceGroup) -> Self {
        Self {
            id: group.id().as_uuid(),
            name: group.name().as_str().to_string(),
            source_folders: group
                .source_folders()
                .iter()
                .map(|folder| folder.as_path().to_path_buf())
                .collect(),
        }
    }

    fn into_aggregate(self) -> Result<SourceGroup, String> {
        let name = Name::new(&self.name).map_err(|error| error.to_string())?;
        let source_folders = self
            .source_folders
            .into_iter()
            .map(AbsolutePath::new)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        SourceGroup::new(SourceGroupId::from_uuid(self.id), name, source_folders)
            .map_err(|error| error.to_string())
    }
}

#[derive(Serialize, Deserialize)]
enum DestinationDocument {
    LocalFolder {
        path: PathBuf,
    },
    UsbDrive {
        device_id: Uuid,
        subfolder: Option<String>,
    },
}

impl DestinationDocument {
    fn from_destination(destination: &Destination) -> Self {
        match destination {
            Destination::LocalFolder { path } => Self::LocalFolder {
                path: path.as_path().to_path_buf(),
            },
            Destination::UsbDrive {
                device_id,
                subfolder,
            } => Self::UsbDrive {
                device_id: device_id.as_uuid(),
                subfolder: subfolder
                    .as_ref()
                    .map(|subfolder| subfolder.as_str().to_string()),
            },
        }
    }

    fn into_destination(self) -> Result<Destination, String> {
        Ok(match self {
            Self::LocalFolder { path } => Destination::LocalFolder {
                path: AbsolutePath::new(path).map_err(|error| error.to_string())?,
            },
            Self::UsbDrive {
                device_id,
                subfolder,
            } => Destination::UsbDrive {
                device_id: DeviceId::from_uuid(device_id),
                subfolder: subfolder
                    .map(|subfolder| RelativePath::new(&subfolder))
                    .transpose()
                    .map_err(|error| error.to_string())?,
            },
        })
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct DestinationGroupDocument {
    id: Uuid,
    name: String,
    destinations: Vec<DestinationDocument>,
}

impl Document for DestinationGroupDocument {
    type Aggregate = DestinationGroup;

    fn from_aggregate(group: &DestinationGroup) -> Self {
        Self {
            id: group.id().as_uuid(),
            name: group.name().as_str().to_string(),
            destinations: group
                .destinations()
                .iter()
                .map(DestinationDocument::from_destination)
                .collect(),
        }
    }

    fn into_aggregate(self) -> Result<DestinationGroup, String> {
        let name = Name::new(&self.name).map_err(|error| error.to_string())?;
        let destinations = self
            .destinations
            .into_iter()
            .map(DestinationDocument::into_destination)
            .collect::<Result<Vec<_>, _>>()?;
        DestinationGroup::new(DestinationGroupId::from_uuid(self.id), name, destinations)
            .map_err(|error| error.to_string())
    }
}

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
pub(super) struct PlanDocument {
    id: Uuid,
    name: String,
    source_group_id: Uuid,
    destination_group_id: Uuid,
    schedule: Option<ScheduleDocument>,
    versions_to_keep: u8,
    is_enabled: bool,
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
        Ok(plan)
    }
}

#[derive(Serialize, Deserialize)]
enum UsbTriggerModeDocument {
    AutoStart,
    AwaitConfirmation,
}

#[derive(Serialize, Deserialize)]
pub(super) struct UsbDeviceDocument {
    id: Uuid,
    label: String,
    trigger_mode: UsbTriggerModeDocument,
}

impl Document for UsbDeviceDocument {
    type Aggregate = UsbDevice;

    fn from_aggregate(device: &UsbDevice) -> Self {
        Self {
            id: device.id().as_uuid(),
            label: device.label().as_str().to_string(),
            trigger_mode: match device.trigger_mode() {
                UsbTriggerMode::AutoStart => UsbTriggerModeDocument::AutoStart,
                UsbTriggerMode::AwaitConfirmation => UsbTriggerModeDocument::AwaitConfirmation,
            },
        }
    }

    fn into_aggregate(self) -> Result<UsbDevice, String> {
        let trigger_mode = match self.trigger_mode {
            UsbTriggerModeDocument::AutoStart => UsbTriggerMode::AutoStart,
            UsbTriggerModeDocument::AwaitConfirmation => UsbTriggerMode::AwaitConfirmation,
        };
        Ok(UsbDevice::new(
            DeviceId::from_uuid(self.id),
            Name::new(&self.label).map_err(|error| error.to_string())?,
            trigger_mode,
        ))
    }
}
