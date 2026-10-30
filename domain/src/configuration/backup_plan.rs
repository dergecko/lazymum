//! What to back up, where to, when, and how many versions to keep.

use jiff::Zoned;

use crate::absolute_path::AbsolutePath;
use crate::configuration::destinations::Destinations;
use crate::configuration::retention_policy::RetentionPolicy;
use crate::configuration::schedule::Schedule;
use crate::configuration::sources::Sources;
use crate::ids::BackupPlanId;
use crate::name::Name;

/// Which folders are backed up where, when, and how many versions are kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupPlan {
    id: BackupPlanId,
    name: Name,
    sources: Sources,
    destinations: Destinations,
    settings: PlanSettings,
    is_enabled: bool,
}

/// When a plan runs, how many versions it keeps, and what a plugged-in drive does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanSettings {
    /// When it runs automatically. `None` for manual and USB runs only.
    pub schedule: Option<Schedule>,
    /// How many versions are kept.
    pub retention_policy: RetentionPolicy,
    /// What happens when one of its USB drives is plugged in.
    pub usb_trigger_mode: UsbTriggerMode,
}

/// What a plan does when one of its USB drives is plugged in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsbTriggerMode {
    /// Back up to the drive at once.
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
        sources: Sources,
        destinations: Destinations,
        settings: PlanSettings,
    ) -> Self {
        Self {
            id,
            name,
            sources,
            destinations,
            settings,
            is_enabled: true,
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
    pub fn sources(&self) -> &Sources {
        &self.sources
    }

    /// Where it is backed up to.
    pub fn destinations(&self) -> &Destinations {
        &self.destinations
    }

    /// When it runs, how many versions it keeps, and what a plugged-in drive does.
    pub fn settings(&self) -> &PlanSettings {
        &self.settings
    }

    /// When the plan runs automatically, if at all.
    pub fn schedule(&self) -> Option<&Schedule> {
        self.settings.schedule.as_ref()
    }

    /// How many versions are kept.
    pub fn retention_policy(&self) -> RetentionPolicy {
        self.settings.retention_policy
    }

    /// Whether schedules and USB triggers start the plan.
    pub fn is_enabled(&self) -> bool {
        self.is_enabled
    }

    /// Changes the name.
    pub fn rename(&mut self, name: Name) {
        self.name = name;
    }

    /// Backs up other folders.
    pub fn change_sources(&mut self, sources: Sources) {
        self.sources = sources;
    }

    /// Backs up to other destinations.
    pub fn change_destinations(&mut self, destinations: Destinations) {
        self.destinations = destinations;
    }

    /// Changes when it runs, how many versions it keeps, and what a plugged-in drive does.
    pub fn change_settings(&mut self, settings: PlanSettings) {
        self.settings = settings;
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
        self.settings.usb_trigger_mode
    }

    /// Next scheduled run after `reference`. `None` when disabled or without a schedule.
    pub fn next_scheduled_run_after(&self, reference: &Zoned) -> Option<Zoned> {
        if !self.is_enabled {
            return None;
        }
        self.schedule()?.next_occurrence_after(reference)
    }
}

/// Fails when one of the local destination folders lies inside a source folder.
///
/// The caller resolves the destinations to folders. USB drives are left out until they are mounted.
pub fn check_destinations_outside_sources(
    sources: &Sources,
    local_destinations: &[AbsolutePath],
) -> Result<(), DestinationInsideSource> {
    for destination in local_destinations {
        if let Some(source) = sources
            .list()
            .iter()
            .find(|source| source.folder.contains(destination))
        {
            return Err(DestinationInsideSource {
                destination: destination.clone(),
                source_folder: source.folder.clone(),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{absolute_path, destination};
    use jiff::civil::time;
    use std::num::NonZeroU8;
    use uuid::Uuid;

    fn plan(schedule: Option<Schedule>) -> BackupPlan {
        BackupPlan::new(
            BackupPlanId::from_uuid(Uuid::nil()),
            Name::new("Daily photos").unwrap(),
            sources(&["/home/anna/photos"]),
            Destinations::new(vec![destination(1, None)]).unwrap(),
            PlanSettings {
                schedule,
                retention_policy: RetentionPolicy::new(NonZeroU8::new(3).unwrap()),
                usb_trigger_mode: UsbTriggerMode::StartAtOnce,
            },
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

    fn sources(paths: &[&str]) -> Sources {
        Sources::new(paths.iter().map(|path| absolute_path(path)).collect()).unwrap()
    }

    fn folders(paths: &[&str]) -> Vec<AbsolutePath> {
        paths.iter().map(|path| absolute_path(path)).collect()
    }

    #[test]
    fn should_be_enabled_when_created() {
        assert!(plan(None).is_enabled());
    }

    #[test]
    fn should_use_the_changed_settings() {
        let mut plan = plan(None);
        let settings = PlanSettings {
            schedule: Some(daily_at_eight()),
            retention_policy: RetentionPolicy::new(NonZeroU8::new(7).unwrap()),
            usb_trigger_mode: UsbTriggerMode::AskFirst,
        };

        plan.change_settings(settings.clone());

        assert_eq!(plan.settings(), &settings);
        assert_eq!(plan.schedule(), Some(&daily_at_eight()));
        assert_eq!(plan.retention_policy().versions_to_keep().get(), 7);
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
        let sources = sources(&["/home/anna/photos"]);
        let destinations = folders(&["/mnt/nas", "/home/anna/backups"]);

        assert_eq!(
            check_destinations_outside_sources(&sources, &destinations),
            Ok(())
        );
    }

    #[test]
    fn should_reject_local_destination_inside_source() {
        let sources = sources(&["/home/anna/documents", "/home/anna/photos"]);
        let destinations = folders(&["/mnt/nas", "/home/anna/photos/backup"]);

        assert_eq!(
            check_destinations_outside_sources(&sources, &destinations),
            Err(DestinationInsideSource {
                destination: absolute_path("/home/anna/photos/backup"),
                source_folder: absolute_path("/home/anna/photos"),
            })
        );
    }
}
