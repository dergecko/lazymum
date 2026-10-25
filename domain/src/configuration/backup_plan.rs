//! What to back up, where to, when, and how many versions to keep.

use jiff::Zoned;

use crate::absolute_path::AbsolutePath;
use crate::configuration::destination_group::{Destination, DestinationGroup};
use crate::configuration::retention_policy::RetentionPolicy;
use crate::configuration::schedule::Schedule;
use crate::configuration::source_group::SourceGroup;
use crate::ids::{BackupPlanId, DestinationGroupId, SourceGroupId};
use crate::name::Name;

/// Links a source group to a destination group with a schedule and a retention policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupPlan {
    id: BackupPlanId,
    name: Name,
    source_group_id: SourceGroupId,
    destination_group_id: DestinationGroupId,
    schedule: Option<Schedule>,
    retention_policy: RetentionPolicy,
    is_enabled: bool,
    usb_trigger_mode: UsbTriggerMode,
}

/// What a plan does when one of its USB drives is plugged in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UsbTriggerMode {
    /// Back up to the drive at once.
    #[default]
    StartAtOnce,
    /// Show the plan as ready and wait for "Backup Now".
    AskFirst,
}

/// A destination lies inside a source, so each backup would also back up the previous ones.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("destination `{destination}` lies inside source `{source_folder}`")]
pub struct DestinationInsideSource {
    /// The local destination folder.
    pub destination: AbsolutePath,
    /// The source folder containing it.
    pub source_folder: AbsolutePath,
}

impl BackupPlan {
    /// Creates an enabled plan. Without a schedule it only runs manually or on USB triggers.
    pub fn new(
        id: BackupPlanId,
        name: Name,
        source_group_id: SourceGroupId,
        destination_group_id: DestinationGroupId,
        schedule: Option<Schedule>,
        retention_policy: RetentionPolicy,
    ) -> Self {
        Self {
            id,
            name,
            source_group_id,
            destination_group_id,
            schedule,
            retention_policy,
            is_enabled: true,
            usb_trigger_mode: UsbTriggerMode::default(),
        }
    }

    /// The plan's id.
    pub fn id(&self) -> BackupPlanId {
        self.id
    }

    /// The plan's name.
    pub fn name(&self) -> &Name {
        &self.name
    }

    /// What is backed up.
    pub fn source_group_id(&self) -> SourceGroupId {
        self.source_group_id
    }

    /// Where it is backed up to.
    pub fn destination_group_id(&self) -> DestinationGroupId {
        self.destination_group_id
    }

    /// When the plan runs automatically, if at all.
    pub fn schedule(&self) -> Option<&Schedule> {
        self.schedule.as_ref()
    }

    /// How many versions are kept.
    pub fn retention_policy(&self) -> RetentionPolicy {
        self.retention_policy
    }

    /// Whether schedules and USB triggers start the plan.
    pub fn is_enabled(&self) -> bool {
        self.is_enabled
    }

    /// Changes the name.
    pub fn rename(&mut self, name: Name) {
        self.name = name;
    }

    /// Backs up a different source group.
    pub fn change_source_group(&mut self, source_group_id: SourceGroupId) {
        self.source_group_id = source_group_id;
    }

    /// Backs up to a different destination group.
    pub fn change_destination_group(&mut self, destination_group_id: DestinationGroupId) {
        self.destination_group_id = destination_group_id;
    }

    /// Sets or removes the schedule.
    pub fn change_schedule(&mut self, schedule: Option<Schedule>) {
        self.schedule = schedule;
    }

    /// Changes how many versions are kept.
    pub fn change_retention_policy(&mut self, retention_policy: RetentionPolicy) {
        self.retention_policy = retention_policy;
    }

    /// Lets schedules and USB triggers start the plan again.
    pub fn enable(&mut self) {
        self.is_enabled = true;
    }

    /// Stops schedules and USB triggers from starting the plan. Manual runs still work.
    pub fn disable(&mut self) {
        self.is_enabled = false;
    }

    /// What the plan does when one of its USB drives is plugged in.
    pub fn usb_trigger_mode(&self) -> UsbTriggerMode {
        self.usb_trigger_mode
    }

    /// Changes what the plan does when one of its USB drives is plugged in.
    pub fn change_usb_trigger_mode(&mut self, usb_trigger_mode: UsbTriggerMode) {
        self.usb_trigger_mode = usb_trigger_mode;
    }

    /// Next scheduled run after `reference`. `None` when disabled or without a schedule.
    pub fn next_scheduled_run_after(&self, reference: &Zoned) -> Option<Zoned> {
        if !self.is_enabled {
            return None;
        }
        self.schedule.as_ref()?.next_occurrence_after(reference)
    }
}

/// Fails when a local destination lies inside a source folder. USB drives are checked once mounted.
pub fn check_destinations_outside_sources(
    source_group: &SourceGroup,
    destination_group: &DestinationGroup,
) -> Result<(), DestinationInsideSource> {
    let local_destinations = destination_group
        .destinations()
        .iter()
        .filter_map(|destination| match destination {
            Destination::LocalFolder { path } => Some(path),
            Destination::UsbDrive { .. } => None,
        });
    for destination in local_destinations {
        if let Some(source_folder) = source_group
            .source_folders()
            .iter()
            .find(|source_folder| source_folder.contains(destination))
        {
            return Err(DestinationInsideSource {
                destination: destination.clone(),
                source_folder: source_folder.clone(),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::DeviceId;
    use crate::test_support::{absolute_path, local_folder};
    use jiff::civil::time;
    use std::num::NonZeroU8;
    use uuid::Uuid;

    fn plan(schedule: Option<Schedule>) -> BackupPlan {
        BackupPlan::new(
            BackupPlanId::from_uuid(Uuid::nil()),
            Name::new("Daily photos").unwrap(),
            SourceGroupId::from_uuid(Uuid::nil()),
            DestinationGroupId::from_uuid(Uuid::nil()),
            schedule,
            RetentionPolicy::new(NonZeroU8::new(3).unwrap()),
        )
    }

    fn daily_at_eight() -> Schedule {
        Schedule::Daily {
            time_of_day: time(8, 0, 0, 0),
        }
    }

    fn zoned(text: &str) -> Zoned {
        text.parse().unwrap()
    }

    fn source_group(paths: &[&str]) -> SourceGroup {
        SourceGroup::new(
            SourceGroupId::from_uuid(Uuid::nil()),
            Name::new("Home").unwrap(),
            paths.iter().map(|path| absolute_path(path)).collect(),
        )
        .unwrap()
    }

    fn destination_group(destinations: Vec<Destination>) -> DestinationGroup {
        DestinationGroup::new(
            DestinationGroupId::from_uuid(Uuid::nil()),
            Name::new("Targets").unwrap(),
            destinations,
        )
        .unwrap()
    }

    #[test]
    fn should_be_enabled_when_created() {
        assert!(plan(None).is_enabled());
    }

    #[test]
    fn should_start_at_once_when_a_drive_is_plugged_in_unless_told_otherwise() {
        let mut plan = plan(None);
        assert_eq!(plan.usb_trigger_mode(), UsbTriggerMode::StartAtOnce);

        plan.change_usb_trigger_mode(UsbTriggerMode::AskFirst);

        assert_eq!(plan.usb_trigger_mode(), UsbTriggerMode::AskFirst);
    }

    #[test]
    fn should_schedule_next_run_from_its_schedule() {
        let next = plan(Some(daily_at_eight()))
            .next_scheduled_run_after(&zoned("2026-03-28T10:00[Europe/Berlin]"));

        assert_eq!(next, Some(zoned("2026-03-29T08:00[Europe/Berlin]")));
    }

    #[test]
    fn should_not_schedule_runs_when_disabled() {
        let mut plan = plan(Some(daily_at_eight()));

        plan.disable();

        assert_eq!(
            plan.next_scheduled_run_after(&zoned("2026-03-28T10:00[Europe/Berlin]")),
            None
        );
    }

    #[test]
    fn should_not_schedule_runs_without_schedule() {
        assert_eq!(
            plan(None).next_scheduled_run_after(&zoned("2026-03-28T10:00[Europe/Berlin]")),
            None
        );
    }

    #[test]
    fn should_accept_destinations_outside_sources() {
        let sources = source_group(&["/home/anna/photos"]);
        let destinations = destination_group(vec![
            local_folder("/mnt/nas"),
            local_folder("/home/anna/backups"),
        ]);

        assert_eq!(
            check_destinations_outside_sources(&sources, &destinations),
            Ok(())
        );
    }

    #[test]
    fn should_reject_local_destination_inside_source() {
        let sources = source_group(&["/home/anna/documents", "/home/anna/photos"]);
        let destinations = destination_group(vec![
            local_folder("/mnt/nas"),
            local_folder("/home/anna/photos/backup"),
        ]);

        assert_eq!(
            check_destinations_outside_sources(&sources, &destinations),
            Err(DestinationInsideSource {
                destination: absolute_path("/home/anna/photos/backup"),
                source_folder: absolute_path("/home/anna/photos"),
            })
        );
    }

    #[test]
    fn should_ignore_usb_destinations_until_they_are_mounted() {
        let sources = source_group(&["/"]);
        let destinations = destination_group(vec![Destination::UsbDrive {
            device_id: DeviceId::from_uuid(Uuid::nil()),
            subfolder: None,
        }]);

        assert_eq!(
            check_destinations_outside_sources(&sources, &destinations),
            Ok(())
        );
    }
}
