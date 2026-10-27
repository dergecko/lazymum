//! Noticing drives being plugged in and out, and starting the backups of a plugged-in drive.

use std::collections::{HashMap, VecDeque};
use std::num::NonZeroU32;
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::Duration;

use api::messages::Event;
use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_plan::UsbTriggerMode;
use domain::ids::BackupPlaceId;
use domain::run::execution_record::RunTrigger;
use domain::usb::retry_policy::RetryPolicy;
use jiff::{SignedDuration, Timestamp};
use tokio::sync::mpsc;

use super::conversion::ToView;
use super::{Engine, Request};
use crate::ports::Ports;
use crate::ports::clock::Clock;
use crate::ports::mounted_volumes::MountedVolumes;
use crate::ports::repository::Repository;
use crate::use_cases::backup_run::RunScope;
use crate::use_cases::drives::{Drives, Recognition};

/// How often the mounted volumes are compared with the last look.
const POLL_INTERVAL: SignedDuration = SignedDuration::from_secs(2);

/// Retries for a drive whose marker can't be read right after mounting: after 1, 2, 4 and 8 seconds.
fn marker_retry_policy() -> RetryPolicy {
    RetryPolicy::new(
        NonZeroU32::new(5).expect("five is not zero"),
        Duration::from_secs(1),
        2.0,
        Duration::from_secs(8),
    )
    .expect("the delays are valid")
}

/// Drives that came and went since the last look.
#[derive(Debug, Default)]
struct DriveChanges {
    plugged_in: Vec<BackupPlaceId>,
    unplugged: Vec<BackupPlaceId>,
    has_volumes_changed: bool,
}

/// A volume whose marker couldn't be read yet, and when to try again.
struct PendingRecognition {
    next_attempt_at: Timestamp,
    remaining_delays: VecDeque<Duration>,
}

/// Looks at the mounted volumes every few seconds and tells the engine about drives that came and went.
pub(super) struct DriveWatcher<P: Ports> {
    ports: Arc<P>,
    drives: Drives<P>,
    requests: mpsc::WeakUnboundedSender<Request>,
    /// The volumes seen at the last look, with the registered drive each one is.
    known_volumes: HashMap<AbsolutePath, Option<BackupPlaceId>>,
    pending: HashMap<AbsolutePath, PendingRecognition>,
}

impl<P: Ports> DriveWatcher<P> {
    pub(super) fn new(ports: Arc<P>, requests: mpsc::WeakUnboundedSender<Request>) -> Self {
        Self {
            drives: Drives::new(Arc::clone(&ports)),
            ports,
            requests,
            known_volumes: HashMap::new(),
            pending: HashMap::new(),
        }
    }

    /// Watches until the engine stops. Drives plugged in before the start count as just plugged in.
    pub(super) async fn run(mut self) {
        let mut next_poll_at = self.ports.clock().now().timestamp();
        loop {
            let now = self.ports.clock().now().timestamp();
            let mut changes = DriveChanges::default();
            if now >= next_poll_at {
                self.compare_volumes(now, &mut changes).await;
                next_poll_at = now.checked_add(POLL_INTERVAL).unwrap_or(now);
            }
            self.retry_pending(now, &mut changes).await;
            if self.report(changes).is_break() {
                return;
            }
            let wake_time = self
                .pending
                .values()
                .map(|pending| pending.next_attempt_at)
                .fold(next_poll_at, Timestamp::min);
            self.ports.clock().sleep_until(wake_time).await;
        }
    }

    async fn compare_volumes(&mut self, now: Timestamp, changes: &mut DriveChanges) {
        let mounted: Vec<AbsolutePath> = self
            .ports
            .mounted_volumes()
            .list()
            .await
            .into_iter()
            .map(|volume| volume.mount_path)
            .collect();
        let gone: Vec<AbsolutePath> = self
            .known_volumes
            .keys()
            .filter(|mount_path| !mounted.contains(mount_path))
            .cloned()
            .collect();
        for mount_path in gone {
            changes.has_volumes_changed = true;
            self.pending.remove(&mount_path);
            if let Some(Some(device_id)) = self.known_volumes.remove(&mount_path) {
                changes.unplugged.push(device_id);
            }
        }
        for mount_path in mounted {
            if self.known_volumes.contains_key(&mount_path) {
                continue;
            }
            changes.has_volumes_changed = true;
            self.known_volumes.insert(mount_path.clone(), None);
            let mut remaining_delays: VecDeque<Duration> =
                marker_retry_policy().retry_delays().collect();
            self.recognize(mount_path, now, &mut remaining_delays, changes)
                .await;
        }
    }

    async fn retry_pending(&mut self, now: Timestamp, changes: &mut DriveChanges) {
        let due: Vec<AbsolutePath> = self
            .pending
            .iter()
            .filter(|(_, pending)| pending.next_attempt_at <= now)
            .map(|(mount_path, _)| mount_path.clone())
            .collect();
        for mount_path in due {
            if let Some(mut pending) = self.pending.remove(&mount_path) {
                self.recognize(mount_path, now, &mut pending.remaining_delays, changes)
                    .await;
            }
        }
    }

    /// Finds out which drive the volume is, or schedules another try while delays are left.
    async fn recognize(
        &mut self,
        mount_path: AbsolutePath,
        now: Timestamp,
        remaining_delays: &mut VecDeque<Duration>,
        changes: &mut DriveChanges,
    ) {
        match self.drives.recognize(&mount_path).await {
            Ok(Recognition::Registered(device_id)) => {
                self.known_volumes.insert(mount_path, Some(device_id));
                changes.plugged_in.push(device_id);
            }
            Ok(Recognition::NotRegistered) => {}
            // A storage failure is retried like a marker that can't be read yet.
            Ok(Recognition::NotReadableYet) | Err(_) => {
                let next_attempt_at = remaining_delays.pop_front().and_then(|delay| {
                    SignedDuration::try_from(delay)
                        .ok()
                        .and_then(|delay| now.checked_add(delay).ok())
                });
                if let Some(next_attempt_at) = next_attempt_at {
                    self.pending.insert(
                        mount_path,
                        PendingRecognition {
                            next_attempt_at,
                            remaining_delays: std::mem::take(remaining_delays),
                        },
                    );
                }
            }
        }
    }

    /// Hands the changes to the engine. Breaks once the engine is gone.
    fn report(&self, changes: DriveChanges) -> ControlFlow<()> {
        let Some(requests) = self.requests.upgrade() else {
            return ControlFlow::Break(());
        };
        if !changes.has_volumes_changed && changes.plugged_in.is_empty() {
            return ControlFlow::Continue(());
        }
        let request = Request::DrivesChanged {
            plugged_in: changes.plugged_in,
            unplugged: changes.unplugged,
        };
        if requests.send(request).is_err() {
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    }
}

impl<P: Ports> Engine<P> {
    /// Starts or readies the plans of plugged-in drives and tells the user interface what changed.
    pub(super) async fn react_to_changed_drives(
        &mut self,
        plugged_in: Vec<BackupPlaceId>,
        unplugged: Vec<BackupPlaceId>,
    ) {
        for device_id in plugged_in {
            // Plans or drives that can't be read now wait for the drive to be plugged in again.
            let plans = self
                .drives
                .plans_backing_up_to(device_id)
                .await
                .unwrap_or_default();
            let drive_label = self
                .ports
                .backup_places()
                .find(device_id)
                .await
                .ok()
                .flatten()
                .map(|device| device.name().as_str().to_string())
                .unwrap_or_default();
            for plan in plans {
                match plan.usb_trigger_mode {
                    UsbTriggerMode::StartAtOnce => {
                        // A plan that is already running keeps running, nothing else is needed.
                        let _ = self
                            .start_run(
                                plan.plan_id,
                                RunTrigger::UsbDrive,
                                RunScope::OnlyDrive(device_id),
                            )
                            .await;
                    }
                    UsbTriggerMode::AskFirst => self.publish(Event::PlanReady {
                        plan_id: plan.plan_id.to_view(),
                        device_id: device_id.to_view(),
                        drive_label: drive_label.clone(),
                    }),
                }
            }
        }
        for device_id in unplugged {
            self.publish(Event::DriveDisconnected {
                device_id: device_id.to_view(),
            });
        }
        self.publish(Event::DrivesChanged);
    }
}
