//! Conversions of names, paths, destinations, groups and plans.

use std::num::NonZeroU8;
use std::path::PathBuf;

use api::messages::RejectionReason;
use api::views::{
    BackupPlaceOverviewView, BackupPlaceView, ConnectedDriveView, DestinationCapabilitiesView,
    DestinationChoiceView, DestinationGroupView, DestinationView, PlaceKindView, PlanSettingsView,
    PlanView, PlanWithGroupsView, SourceGroupView, UsbTriggerModeView,
};
use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_place::{BackupPlace, PlaceKind};
use domain::configuration::backup_plan::{BackupPlan, UsbTriggerMode};
use domain::configuration::destination_group::{Destination, DestinationGroup};
use domain::configuration::retention_policy::RetentionPolicy;
use domain::configuration::source_group::SourceGroup;
use domain::name::Name;
use domain::relative_path::RelativePath;
use domain::snapshot::change_plan::DestinationCapabilities;

use crate::use_cases::backup_places::PlaceOverview;
use crate::use_cases::configuration::{DestinationChoice, PlanSettings, PlanWithGroups};
use crate::use_cases::drives::ConnectedDrive;

use super::{IntoDomain, IntoRejection, ToView, TryIntoDomain};

impl TryIntoDomain for String {
    type Domain = Name;

    fn try_into_domain(self) -> Result<Name, RejectionReason> {
        Name::new(&self).map_err(IntoRejection::into_rejection)
    }
}

impl TryIntoDomain for PathBuf {
    type Domain = AbsolutePath;

    fn try_into_domain(self) -> Result<AbsolutePath, RejectionReason> {
        AbsolutePath::new(self).map_err(IntoRejection::into_rejection)
    }
}

impl ToView for AbsolutePath {
    type View = PathBuf;

    fn to_view(&self) -> PathBuf {
        self.as_path().to_path_buf()
    }
}

impl TryIntoDomain for DestinationView {
    type Domain = Destination;

    fn try_into_domain(self) -> Result<Destination, RejectionReason> {
        Ok(Destination {
            place_id: self.place_id.into_domain(),
            subfolder: self
                .subfolder
                .map(|subfolder| match RelativePath::new(&subfolder) {
                    Ok(relative_path) => Ok(relative_path),
                    Err(_) => Err(RejectionReason::InvalidSubfolder { subfolder }),
                })
                .transpose()?,
        })
    }
}

impl ToView for Destination {
    type View = DestinationView;

    fn to_view(&self) -> DestinationView {
        DestinationView {
            place_id: self.place_id.to_view(),
            subfolder: self
                .subfolder
                .as_ref()
                .map(|subfolder| subfolder.as_str().to_string()),
        }
    }
}

impl TryIntoDomain for DestinationChoiceView {
    type Domain = DestinationChoice;

    fn try_into_domain(self) -> Result<DestinationChoice, RejectionReason> {
        Ok(match self {
            DestinationChoiceView::Place(destination) => {
                DestinationChoice::Place(destination.try_into_domain()?)
            }
            DestinationChoiceView::NewFolder { path } => {
                DestinationChoice::NewFolder(path.try_into_domain()?)
            }
        })
    }
}

impl ToView for SourceGroup {
    type View = SourceGroupView;

    fn to_view(&self) -> SourceGroupView {
        SourceGroupView {
            id: self.id().to_view(),
            name: self.name().as_str().to_string(),
            source_folders: self.source_folders().to_view(),
        }
    }
}

impl ToView for DestinationGroup {
    type View = DestinationGroupView;

    fn to_view(&self) -> DestinationGroupView {
        DestinationGroupView {
            id: self.id().to_view(),
            name: self.name().as_str().to_string(),
            destinations: self.destinations().to_view(),
        }
    }
}

impl TryIntoDomain for PlanSettingsView {
    type Domain = PlanSettings;

    fn try_into_domain(self) -> Result<PlanSettings, RejectionReason> {
        let versions_to_keep =
            NonZeroU8::new(self.versions_to_keep).ok_or(RejectionReason::ZeroVersionsToKeep)?;
        Ok(PlanSettings {
            name: self.name.try_into_domain()?,
            source_group_id: self.source_group_id.into_domain(),
            destination_group_id: self.destination_group_id.into_domain(),
            schedule: self
                .schedule
                .map(TryIntoDomain::try_into_domain)
                .transpose()?,
            retention_policy: RetentionPolicy::new(versions_to_keep),
            usb_trigger_mode: self.usb_trigger_mode.into_domain(),
        })
    }
}

impl IntoDomain for UsbTriggerModeView {
    type Domain = UsbTriggerMode;

    fn into_domain(self) -> UsbTriggerMode {
        match self {
            UsbTriggerModeView::StartAtOnce => UsbTriggerMode::StartAtOnce,
            UsbTriggerModeView::AskFirst => UsbTriggerMode::AskFirst,
        }
    }
}

impl ToView for UsbTriggerMode {
    type View = UsbTriggerModeView;

    fn to_view(&self) -> UsbTriggerModeView {
        match self {
            UsbTriggerMode::StartAtOnce => UsbTriggerModeView::StartAtOnce,
            UsbTriggerMode::AskFirst => UsbTriggerModeView::AskFirst,
        }
    }
}

impl ToView for BackupPlace {
    type View = BackupPlaceView;

    fn to_view(&self) -> BackupPlaceView {
        BackupPlaceView {
            id: self.id().to_view(),
            name: self.name().as_str().to_string(),
            kind: match self.kind() {
                PlaceKind::Folder { path } => PlaceKindView::Folder {
                    path: path.to_view(),
                },
                PlaceKind::UsbDrive => PlaceKindView::UsbDrive,
            },
        }
    }
}

impl ToView for PlaceOverview {
    type View = BackupPlaceOverviewView;

    fn to_view(&self) -> BackupPlaceOverviewView {
        BackupPlaceOverviewView {
            place: self.place.to_view(),
            used_by: self
                .used_by
                .iter()
                .map(|name| name.as_str().to_string())
                .collect(),
            location: self.root.as_ref().map(ToView::to_view),
            free_space_in_bytes: self.free_space_in_bytes,
            capabilities: self.capabilities.as_ref().map(ToView::to_view),
        }
    }
}

impl ToView for DestinationCapabilities {
    type View = DestinationCapabilitiesView;

    fn to_view(&self) -> DestinationCapabilitiesView {
        DestinationCapabilitiesView {
            supports_hard_links: self.supports_hard_links,
            supports_symbolic_links: self.supports_symbolic_links,
            maximum_file_size_in_bytes: self.maximum_file_size_in_bytes,
        }
    }
}

impl ToView for ConnectedDrive {
    type View = ConnectedDriveView;

    fn to_view(&self) -> ConnectedDriveView {
        ConnectedDriveView {
            mount_path: self.mount_path.to_view(),
            volume_label: self.volume_label.clone(),
            registered: self.registered.as_ref().map(ToView::to_view),
            capabilities: self.capabilities.as_ref().map(ToView::to_view),
        }
    }
}

/// Longest group name suffix kept, so the plan name always fits next to it.
const MAXIMUM_GROUP_SUFFIX_LENGTH: usize = 30;

fn group_suffix(suffix: &str) -> String {
    suffix.chars().take(MAXIMUM_GROUP_SUFFIX_LENGTH).collect()
}

impl TryIntoDomain for PlanWithGroupsView {
    type Domain = PlanWithGroups;

    fn try_into_domain(self) -> Result<PlanWithGroups, RejectionReason> {
        let versions_to_keep =
            NonZeroU8::new(self.versions_to_keep).ok_or(RejectionReason::ZeroVersionsToKeep)?;
        Ok(PlanWithGroups {
            name: self.name.try_into_domain()?,
            source_folders: self.source_folders.try_into_domain()?,
            destinations: self.destinations.try_into_domain()?,
            schedule: self
                .schedule
                .map(TryIntoDomain::try_into_domain)
                .transpose()?,
            retention_policy: RetentionPolicy::new(versions_to_keep),
            usb_trigger_mode: self.usb_trigger_mode.into_domain(),
            source_group_suffix: group_suffix(&self.source_group_suffix),
            destination_group_suffix: group_suffix(&self.destination_group_suffix),
        })
    }
}

impl ToView for BackupPlan {
    type View = PlanView;

    fn to_view(&self) -> PlanView {
        PlanView {
            id: self.id().to_view(),
            settings: PlanSettingsView {
                name: self.name().as_str().to_string(),
                source_group_id: self.source_group_id().to_view(),
                destination_group_id: self.destination_group_id().to_view(),
                schedule: self.schedule().map(ToView::to_view),
                versions_to_keep: self.retention_policy().versions_to_keep().get(),
                usb_trigger_mode: self.usb_trigger_mode().to_view(),
            },
            is_enabled: self.is_enabled(),
            // Depends on the history and the time, so the engine fills it in.
            next_scheduled_run_at: None,
        }
    }
}

#[cfg(test)]
mod tests {

    use std::path::PathBuf;

    use api::ids as api_ids;
    use api::messages::RejectionReason;
    use api::views::{DestinationView, PlanSettingsView, ScheduleView, TimeOfDayView, WeekdayView};

    use domain::configuration::schedule::{Schedule, Weekdays};

    use domain::name::Name;

    use jiff::civil::{Weekday, time};

    use test_case::test_case;
    use uuid::Uuid;

    use super::*;
    use crate::testing::paths::{absolute_path, path};
    use crate::testing::places::{drive_destination, folder_destination};

    fn settings() -> PlanSettingsView {
        PlanSettingsView {
            name: "Daily photos".to_string(),
            source_group_id: api_ids::SourceGroupId(Uuid::from_u128(1)),
            destination_group_id: api_ids::DestinationGroupId(Uuid::from_u128(2)),
            schedule: Some(ScheduleView::Weekly {
                weekdays: vec![WeekdayView::Monday, WeekdayView::Friday],
                time_of_day: TimeOfDayView {
                    hour: 8,
                    minute: 30,
                },
            }),
            versions_to_keep: 3,
            usb_trigger_mode: UsbTriggerModeView::AskFirst,
        }
    }

    #[test]
    fn should_convert_valid_plan_settings_into_domain_values() {
        let converted = settings().try_into_domain().unwrap();

        assert_eq!(converted.name, Name::new("Daily photos").unwrap());
        assert_eq!(converted.source_group_id.as_uuid(), Uuid::from_u128(1));
        assert_eq!(converted.destination_group_id.as_uuid(), Uuid::from_u128(2));
        assert_eq!(
            converted.schedule,
            Some(Schedule::Weekly {
                weekdays: Weekdays::new([Weekday::Monday, Weekday::Friday]).unwrap(),
                time_of_day: time(8, 30, 0, 0),
            })
        );
        assert_eq!(converted.retention_policy.versions_to_keep().get(), 3);
        assert_eq!(converted.usb_trigger_mode, UsbTriggerMode::AskFirst);
    }

    #[test_case(UsbTriggerMode::StartAtOnce ; "start at once")]
    #[test_case(UsbTriggerMode::AskFirst ; "ask first")]
    fn should_convert_the_usb_trigger_mode_both_ways(usb_trigger_mode: UsbTriggerMode) {
        assert_eq!(usb_trigger_mode.to_view().into_domain(), usb_trigger_mode);
    }

    #[test_case(PlanSettingsView { name: "  ".to_string(), ..settings() }, RejectionReason::EmptyName ; "empty name")]
    #[test_case(PlanSettingsView { name: "x".repeat(101), ..settings() }, RejectionReason::NameTooLong { maximum_length: 100 } ; "name too long")]
    #[test_case(PlanSettingsView { schedule: Some(ScheduleView::Daily { time_of_day: TimeOfDayView { hour: 24, minute: 0 } }), ..settings() }, RejectionReason::InvalidTimeOfDay { hour: 24, minute: 0 } ; "hour out of range")]
    #[test_case(PlanSettingsView { schedule: Some(ScheduleView::Daily { time_of_day: TimeOfDayView { hour: 200, minute: 0 } }), ..settings() }, RejectionReason::InvalidTimeOfDay { hour: 200, minute: 0 } ; "hour beyond a signed byte")]
    #[test_case(PlanSettingsView { schedule: Some(ScheduleView::Weekly { weekdays: Vec::new(), time_of_day: TimeOfDayView { hour: 8, minute: 0 } }), ..settings() }, RejectionReason::NoWeekdaysSelected ; "weekly without weekdays")]
    #[test_case(PlanSettingsView { schedule: Some(ScheduleView::EveryNumberOfHours { hours: 0 }), ..settings() }, RejectionReason::ZeroHourInterval ; "zero hour interval")]
    #[test_case(PlanSettingsView { versions_to_keep: 0, ..settings() }, RejectionReason::ZeroVersionsToKeep ; "zero versions")]
    fn should_reject_invalid_plan_settings(settings: PlanSettingsView, expected: RejectionReason) {
        assert_eq!(settings.try_into_domain().map(|_| ()), Err(expected));
    }

    #[test]
    fn should_reject_relative_folder() {
        assert_eq!(
            vec![PathBuf::from("photos")].try_into_domain(),
            Err(RejectionReason::PathNotAbsolute {
                path: PathBuf::from("photos")
            })
        );
    }

    #[test]
    fn should_reject_folder_with_parent_component() {
        let folder = path("/home/anna/../bob");

        assert_eq!(
            folder.clone().try_into_domain(),
            Err(RejectionReason::PathContainsParentComponent { path: folder })
        );
    }

    #[test]
    fn should_reject_a_subfolder_leaving_the_place() {
        let destination = DestinationView {
            place_id: api_ids::BackupPlaceId(Uuid::from_u128(4)),
            subfolder: Some("../outside".to_string()),
        };

        assert_eq!(
            destination.try_into_domain(),
            Err(RejectionReason::InvalidSubfolder {
                subfolder: "../outside".to_string()
            })
        );
    }

    #[test]
    fn should_keep_a_destination_unchanged_through_its_view() {
        let destinations = [
            folder_destination("/mnt/nas"),
            drive_destination(4, Some("backups/anna")),
        ];

        for destination in destinations {
            assert_eq!(destination.to_view().try_into_domain(), Ok(destination));
        }
    }

    fn new_plan() -> PlanWithGroupsView {
        PlanWithGroupsView {
            name: "Photos".to_string(),
            source_folders: vec![path("/home/anna/photos")],
            destinations: vec![DestinationChoiceView::NewFolder {
                path: path("/mnt/nas"),
            }],
            schedule: Some(ScheduleView::EveryNumberOfHours { hours: 6 }),
            versions_to_keep: 5,
            usb_trigger_mode: UsbTriggerModeView::StartAtOnce,
            source_group_suffix: " (folders)".to_string(),
            destination_group_suffix: " (destinations)".to_string(),
        }
    }

    #[test]
    fn should_convert_a_new_plan_into_domain_values() {
        let converted = new_plan().try_into_domain().unwrap();

        assert_eq!(converted.name, Name::new("Photos").unwrap());
        assert_eq!(
            converted.source_folders,
            vec![absolute_path("/home/anna/photos")]
        );
        assert_eq!(
            converted.destinations,
            vec![DestinationChoice::NewFolder(absolute_path("/mnt/nas"))]
        );
        assert!(converted.schedule.is_some());
        assert_eq!(converted.retention_policy.versions_to_keep().get(), 5);
    }

    #[test]
    fn should_cut_group_name_suffixes_too_long_for_a_name() {
        let new_plan = PlanWithGroupsView {
            source_group_suffix: "x".repeat(200),
            ..new_plan()
        };

        let converted = new_plan.try_into_domain().unwrap();

        assert_eq!(
            converted.source_group_suffix,
            "x".repeat(MAXIMUM_GROUP_SUFFIX_LENGTH)
        );
    }

    #[test_case(PlanWithGroupsView { name: String::new(), ..new_plan() }, RejectionReason::EmptyName ; "empty name")]
    #[test_case(PlanWithGroupsView { source_folders: vec![PathBuf::from("photos")], ..new_plan() }, RejectionReason::PathNotAbsolute { path: PathBuf::from("photos") } ; "relative folder")]
    #[test_case(PlanWithGroupsView { versions_to_keep: 0, ..new_plan() }, RejectionReason::ZeroVersionsToKeep ; "zero versions")]
    fn should_reject_an_invalid_new_plan(new_plan: PlanWithGroupsView, expected: RejectionReason) {
        assert_eq!(new_plan.try_into_domain().map(|_| ()), Err(expected));
    }
}
