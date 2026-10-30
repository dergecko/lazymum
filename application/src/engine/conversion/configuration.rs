//! Conversions of names, paths, destinations and plans.

use std::path::PathBuf;

use api::messages::RejectionReason;
use api::views::{
    BackupOnPlaceView, BackupPlaceOverviewView, BackupPlaceView, ConnectedDriveView,
    DestinationCapabilitiesView, DestinationChoiceView, DestinationView, PlaceKindView,
    PlanAdoptionView, PlanChoicesView, PlanOnPlaceView, PlanOptionsView, PlanSettingsView,
    PlanView, SourceView, UsbTriggerModeView, WaitingSyncView,
};
use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_place::{BackupPlace, PlaceKind};
use domain::configuration::backup_plan::{BackupPlan, PlanSettings, UsbTriggerMode};
use domain::configuration::destinations::Destination;
use domain::configuration::retention_policy::RetentionPolicy;
use domain::configuration::sources::{Source, SourceName};
use domain::name::Name;
use domain::relative_path::RelativePath;
use domain::snapshot::change_plan::DestinationCapabilities;

use crate::use_cases::backup_places::PlaceOverview;
use crate::use_cases::backup_run::WaitingSync;
use crate::use_cases::configuration::{DestinationChoice, PlanAdoption, PlanChoices};
use crate::use_cases::drives::ConnectedDrive;
use crate::use_cases::plans_on_place::PlanOnPlace;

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
                .and_then(|typed| tidy_subfolder(&typed))
                .map(|subfolder| match RelativePath::new(&subfolder) {
                    Ok(relative_path) => Ok(relative_path),
                    Err(_) => Err(RejectionReason::InvalidSubfolder { subfolder }),
                })
                .transpose()?,
        })
    }
}

/// A typed folder inside a place, `/`-separated whichever separator the user typed, `None` for the place itself.
fn tidy_subfolder(typed: &str) -> Option<String> {
    let subfolder = typed.trim().replace('\\', "/");
    let subfolder = subfolder.trim_matches('/').trim();
    (!subfolder.is_empty()).then(|| subfolder.to_string())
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

impl TryIntoDomain for PlanChoicesView {
    type Domain = PlanChoices;

    fn try_into_domain(self) -> Result<PlanChoices, RejectionReason> {
        Ok(PlanChoices {
            settings: self.options.try_into_domain()?,
            name: self.name.try_into_domain()?,
            source_folders: self.source_folders.try_into_domain()?,
            destinations: self.destinations.try_into_domain()?,
        })
    }
}

impl TryIntoDomain for SourceView {
    type Domain = Source;

    fn try_into_domain(self) -> Result<Source, RejectionReason> {
        Ok(Source {
            name: SourceName::new(&self.name)
                .map_err(|_| RejectionReason::InvalidSourceName { name: self.name })?,
            folder: self.folder.try_into_domain()?,
        })
    }
}

impl TryIntoDomain for PlanAdoptionView {
    type Domain = PlanAdoption;

    fn try_into_domain(self) -> Result<PlanAdoption, RejectionReason> {
        Ok(PlanAdoption {
            settings: self.options.try_into_domain()?,
            plan_id: self.plan_id.into_domain(),
            name: self.name.try_into_domain()?,
            sources: self.sources.try_into_domain()?,
            destinations: self.destinations.try_into_domain()?,
        })
    }
}

impl TryIntoDomain for PlanOptionsView {
    type Domain = PlanSettings;

    fn try_into_domain(self) -> Result<PlanSettings, RejectionReason> {
        Ok(PlanSettings {
            schedule: self
                .schedule
                .map(TryIntoDomain::try_into_domain)
                .transpose()?,
            retention_policy: RetentionPolicy::new(self.versions_to_keep)
                .map_err(IntoRejection::into_rejection)?,
            usb_trigger_mode: self.usb_trigger_mode.into_domain(),
        })
    }
}

impl ToView for PlanOnPlace {
    type View = PlanOnPlaceView;

    fn to_view(&self) -> PlanOnPlaceView {
        PlanOnPlaceView {
            plan_id: self.plan_id.to_view(),
            plan_name: self
                .plan_name
                .as_ref()
                .map(|name| name.as_str().to_string()),
            versions_to_keep: self
                .retention_policy
                .map(|policy| policy.versions_to_keep().get()),
            newest_backup: self
                .newest_snapshot
                .as_ref()
                .map(|snapshot| BackupOnPlaceView {
                    backed_up_at: snapshot.id.created_at(),
                    computer_name: snapshot
                        .info
                        .as_ref()
                        .map(|info| info.computer.name.as_str().to_string()),
                    source_names: snapshot
                        .info
                        .iter()
                        .flat_map(|info| &info.source_names)
                        .map(|name| name.as_str().to_string())
                        .collect(),
                }),
            is_set_up_here: self.is_set_up_here,
        }
    }
}

impl ToView for WaitingSync {
    type View = WaitingSyncView;

    fn to_view(&self) -> WaitingSyncView {
        WaitingSyncView {
            computer_name: self.computer.name.as_str().to_string(),
            backed_up_at: self.snapshot.created_at(),
        }
    }
}

impl ToView for PlanSettings {
    type View = PlanOptionsView;

    fn to_view(&self) -> PlanOptionsView {
        PlanOptionsView {
            schedule: self.schedule.as_ref().map(ToView::to_view),
            versions_to_keep: self.retention_policy.versions_to_keep().get(),
            usb_trigger_mode: self.usb_trigger_mode.to_view(),
        }
    }
}

impl ToView for BackupPlan {
    type View = PlanView;

    fn to_view(&self) -> PlanView {
        PlanView {
            id: self.id().to_view(),
            settings: PlanSettingsView {
                name: self.name().as_str().to_string(),
                source_folders: self.sources().folders().to_view(),
                destinations: self.destinations().list().to_view(),
                options: self.settings().to_view(),
            },
            is_enabled: self.is_enabled(),
            // Depends on the history and the time, so the engine fills it in.
            next_scheduled_run_at: None,
            waiting_sync: None,
        }
    }
}

#[cfg(test)]
mod tests {

    use std::path::PathBuf;

    use api::ids as api_ids;
    use api::messages::RejectionReason;
    use api::views::{DestinationView, ScheduleView, TimeOfDayView, WeekdayView};

    use domain::configuration::schedule::{Schedule, Weekdays};

    use domain::name::Name;

    use jiff::civil::{Weekday, time};

    use test_case::test_case;
    use uuid::Uuid;

    use super::*;
    use crate::testing::paths::{absolute_path, path};
    use crate::testing::places::{drive_destination, folder_destination};

    #[test_case(UsbTriggerMode::StartAtOnce ; "start at once")]
    #[test_case(UsbTriggerMode::AskFirst ; "ask first")]
    fn should_convert_the_usb_trigger_mode_both_ways(usb_trigger_mode: UsbTriggerMode) {
        assert_eq!(usb_trigger_mode.to_view().into_domain(), usb_trigger_mode);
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

    #[test_case("", None ; "the place itself")]
    #[test_case(" / ", None ; "only slashes and spaces")]
    #[test_case("  Backups ", Some("Backups") ; "spaces around")]
    #[test_case("Backups\\Photos", Some("Backups/Photos") ; "windows separators")]
    #[test_case("/Backups/", Some("Backups") ; "slashes around")]
    fn should_tidy_up_a_typed_subfolder(typed: &str, expected: Option<&str>) {
        let destination = DestinationView {
            place_id: api_ids::BackupPlaceId(Uuid::from_u128(4)),
            subfolder: Some(typed.to_string()),
        };

        let converted = destination.try_into_domain().unwrap();

        assert_eq!(
            converted.subfolder.as_ref().map(RelativePath::as_str),
            expected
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

    fn new_plan() -> PlanChoicesView {
        PlanChoicesView {
            name: "Photos".to_string(),
            source_folders: vec![path("/home/anna/photos")],
            destinations: vec![DestinationChoiceView::NewFolder {
                path: path("/mnt/nas"),
            }],
            options: PlanOptionsView {
                schedule: Some(ScheduleView::Weekly {
                    weekdays: vec![WeekdayView::Monday, WeekdayView::Friday],
                    time_of_day: TimeOfDayView {
                        hour: 8,
                        minute: 30,
                    },
                }),
                versions_to_keep: 5,
                usb_trigger_mode: UsbTriggerModeView::StartAtOnce,
            },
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
        assert_eq!(
            converted.settings.schedule,
            Some(Schedule::Weekly {
                weekdays: Weekdays::new([Weekday::Monday, Weekday::Friday]).unwrap(),
                time_of_day: time(8, 30, 0, 0),
            })
        );
        assert_eq!(
            converted.settings.retention_policy.versions_to_keep().get(),
            5
        );
    }

    #[test]
    fn should_tell_the_window_the_same_numbers_of_versions_the_domain_allows() {
        use domain::configuration::retention_policy as domain_retention;

        assert_eq!(
            api::views::DEFAULT_VERSIONS_TO_KEEP,
            domain_retention::DEFAULT_VERSIONS_TO_KEEP
        );
        assert_eq!(
            api::views::MAXIMUM_VERSIONS_TO_KEEP,
            domain_retention::MAXIMUM_VERSIONS_TO_KEEP
        );
    }

    fn new_plan_with(change: impl FnOnce(&mut PlanOptionsView)) -> PlanChoicesView {
        let mut plan = new_plan();
        change(&mut plan.options);
        plan
    }

    #[test_case(PlanChoicesView { name: String::new(), ..new_plan() }, RejectionReason::EmptyName ; "empty name")]
    #[test_case(PlanChoicesView { source_folders: vec![PathBuf::from("photos")], ..new_plan() }, RejectionReason::PathNotAbsolute { path: PathBuf::from("photos") } ; "relative folder")]
    #[test_case(PlanChoicesView { name: "x".repeat(101), ..new_plan() }, RejectionReason::NameTooLong { maximum_length: 100 } ; "name too long")]
    #[test_case(new_plan_with(|options| options.schedule = Some(ScheduleView::Daily { time_of_day: TimeOfDayView { hour: 24, minute: 0 } })), RejectionReason::InvalidTimeOfDay { hour: 24, minute: 0 } ; "hour out of range")]
    #[test_case(new_plan_with(|options| options.schedule = Some(ScheduleView::Daily { time_of_day: TimeOfDayView { hour: 200, minute: 0 } })), RejectionReason::InvalidTimeOfDay { hour: 200, minute: 0 } ; "hour beyond a signed byte")]
    #[test_case(new_plan_with(|options| options.schedule = Some(ScheduleView::Weekly { weekdays: Vec::new(), time_of_day: TimeOfDayView { hour: 8, minute: 0 } })), RejectionReason::NoWeekdaysSelected ; "weekly without weekdays")]
    #[test_case(new_plan_with(|options| options.schedule = Some(ScheduleView::EveryNumberOfHours { hours: 0 })), RejectionReason::ZeroHourInterval ; "zero hour interval")]
    #[test_case(new_plan_with(|options| options.versions_to_keep = 0), RejectionReason::VersionsToKeepOutOfRange { maximum: 50 } ; "zero versions")]
    #[test_case(new_plan_with(|options| options.versions_to_keep = 51), RejectionReason::VersionsToKeepOutOfRange { maximum: 50 } ; "too many versions")]
    fn should_reject_an_invalid_new_plan(new_plan: PlanChoicesView, expected: RejectionReason) {
        assert_eq!(new_plan.try_into_domain().map(|_| ()), Err(expected));
    }
}
