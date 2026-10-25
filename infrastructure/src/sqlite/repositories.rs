//! The repository ports, implemented on the document tables.

use std::future::Future;

use application::ports::repository::{Aggregate, Repository, RepositoryError};
use domain::configuration::backup_plan::BackupPlan;
use domain::configuration::destination_group::DestinationGroup;
use domain::configuration::source_group::SourceGroup;
use domain::configuration::usb_device::UsbDevice;

use super::documents::{
    DestinationGroupDocument, Document, PlanDocument, SourceGroupDocument, UsbDeviceDocument,
};
use super::{IntoRepositoryError, SqliteDatabase};

/// Implements [`Repository`] for an aggregate stored as a document, given the table's statements.
///
/// The statements are literals so sqlx checks them against the schema at compile time.
macro_rules! document_repository {
    (
        $aggregate:ty,
        $document:ty,
        find: $find:literal,
        list: $list:literal,
        save: $save:literal,
        delete: $delete:literal $(,)?
    ) => {
        impl Repository<$aggregate> for SqliteDatabase {
            fn save(
                &self,
                aggregate: &$aggregate,
            ) -> impl Future<Output = Result<(), RepositoryError>> + Send {
                let id = Aggregate::id(aggregate).to_string();
                let document = serde_json::to_string(&<$document>::from_aggregate(aggregate));
                async move {
                    let document = document.map_err(IntoRepositoryError::into_repository_error)?;
                    sqlx::query!($save, id, document)
                        .execute(&self.pool)
                        .await
                        .map_err(IntoRepositoryError::into_repository_error)?;
                    Ok(())
                }
            }

            fn find(
                &self,
                id: <$aggregate as Aggregate>::Id,
            ) -> impl Future<Output = Result<Option<$aggregate>, RepositoryError>> + Send {
                let id = id.to_string();
                async move {
                    let document = sqlx::query_scalar!($find, id)
                        .fetch_optional(&self.pool)
                        .await
                        .map_err(IntoRepositoryError::into_repository_error)?;
                    document
                        .map(|document| read_document::<$document>(&document))
                        .transpose()
                }
            }

            fn list(
                &self,
            ) -> impl Future<Output = Result<Vec<$aggregate>, RepositoryError>> + Send {
                async move {
                    let documents = sqlx::query_scalar!($list)
                        .fetch_all(&self.pool)
                        .await
                        .map_err(IntoRepositoryError::into_repository_error)?;
                    documents
                        .iter()
                        .map(|document| read_document::<$document>(document))
                        .collect()
                }
            }

            fn delete(
                &self,
                id: <$aggregate as Aggregate>::Id,
            ) -> impl Future<Output = Result<(), RepositoryError>> + Send {
                let id = id.to_string();
                async move {
                    sqlx::query!($delete, id)
                        .execute(&self.pool)
                        .await
                        .map_err(IntoRepositoryError::into_repository_error)?;
                    Ok(())
                }
            }
        }
    };
}

/// Parses a stored document and rebuilds the aggregate through the domain's rules.
pub(super) fn read_document<D: Document>(text: &str) -> Result<D::Aggregate, RepositoryError> {
    let document: D =
        serde_json::from_str(text).map_err(IntoRepositoryError::into_repository_error)?;
    document.into_aggregate().map_err(RepositoryError::Corrupt)
}

document_repository!(
    SourceGroup,
    SourceGroupDocument,
    find: "SELECT document FROM source_groups WHERE id = ?",
    list: "SELECT document FROM source_groups",
    save: "INSERT INTO source_groups (id, document) VALUES (?, ?)
           ON CONFLICT (id) DO UPDATE SET document = excluded.document",
    delete: "DELETE FROM source_groups WHERE id = ?",
);

document_repository!(
    DestinationGroup,
    DestinationGroupDocument,
    find: "SELECT document FROM destination_groups WHERE id = ?",
    list: "SELECT document FROM destination_groups",
    save: "INSERT INTO destination_groups (id, document) VALUES (?, ?)
           ON CONFLICT (id) DO UPDATE SET document = excluded.document",
    delete: "DELETE FROM destination_groups WHERE id = ?",
);

document_repository!(
    BackupPlan,
    PlanDocument,
    find: "SELECT document FROM plans WHERE id = ?",
    list: "SELECT document FROM plans",
    save: "INSERT INTO plans (id, document) VALUES (?, ?)
           ON CONFLICT (id) DO UPDATE SET document = excluded.document",
    delete: "DELETE FROM plans WHERE id = ?",
);

document_repository!(
    UsbDevice,
    UsbDeviceDocument,
    find: "SELECT document FROM usb_devices WHERE id = ?",
    list: "SELECT document FROM usb_devices",
    save: "INSERT INTO usb_devices (id, document) VALUES (?, ?)
           ON CONFLICT (id) DO UPDATE SET document = excluded.document",
    delete: "DELETE FROM usb_devices WHERE id = ?",
);

#[cfg(test)]
mod tests {
    use application::testing::paths::absolute_path;
    use application::testing::repository_contract::check_repository_contract;
    use std::num::NonZeroU8;

    use domain::configuration::backup_plan::UsbTriggerMode;
    use domain::configuration::destination_group::Destination;
    use domain::configuration::retention_policy::RetentionPolicy;
    use domain::configuration::schedule::{Schedule, Weekdays};
    use domain::ids::{BackupPlanId, DestinationGroupId, DeviceId, SourceGroupId};
    use domain::name::Name;
    use domain::relative_path::RelativePath;
    use jiff::civil::{Weekday, time};
    use uuid::Uuid;

    use super::*;

    async fn database() -> SqliteDatabase {
        SqliteDatabase::in_memory().await.unwrap()
    }

    fn source_group(id: u128, name: &str, folder: &str) -> SourceGroup {
        SourceGroup::new(
            SourceGroupId::from_uuid(Uuid::from_u128(id)),
            Name::new(name).unwrap(),
            vec![absolute_path(folder)],
        )
        .unwrap()
    }

    #[tokio::test]
    async fn should_satisfy_the_repository_contract_for_source_groups() {
        check_repository_contract(
            database,
            source_group(1, "Documents", "/home/anna/documents"),
            source_group(2, "Photos", "/home/anna/photos"),
            source_group(1, "Documents renamed", "/home/anna/papers"),
        )
        .await;
    }

    fn destination_group(id: u128, name: &str, destinations: Vec<Destination>) -> DestinationGroup {
        DestinationGroup::new(
            DestinationGroupId::from_uuid(Uuid::from_u128(id)),
            Name::new(name).unwrap(),
            destinations,
        )
        .unwrap()
    }

    fn usb_drive(device: u128, subfolder: Option<&str>) -> Destination {
        Destination::UsbDrive {
            device_id: DeviceId::from_uuid(Uuid::from_u128(device)),
            subfolder: subfolder.map(|subfolder| RelativePath::new(subfolder).unwrap()),
        }
    }

    fn plan(id: u128, name: &str, schedule: Option<Schedule>, is_enabled: bool) -> BackupPlan {
        let mut plan = BackupPlan::new(
            BackupPlanId::from_uuid(Uuid::from_u128(id)),
            Name::new(name).unwrap(),
            SourceGroupId::from_uuid(Uuid::from_u128(10)),
            DestinationGroupId::from_uuid(Uuid::from_u128(20)),
            schedule,
            RetentionPolicy::new(NonZeroU8::new(4).unwrap()),
        );
        if !is_enabled {
            plan.disable();
        }
        plan
    }

    fn usb_device(id: u128, label: &str) -> UsbDevice {
        UsbDevice::new(
            DeviceId::from_uuid(Uuid::from_u128(id)),
            Name::new(label).unwrap(),
        )
    }

    #[tokio::test]
    async fn should_satisfy_the_repository_contract_for_destination_groups() {
        check_repository_contract(
            database,
            destination_group(
                1,
                "NAS",
                vec![Destination::LocalFolder {
                    path: absolute_path("/mnt/nas"),
                }],
            ),
            destination_group(
                2,
                "USB",
                vec![usb_drive(7, Some("backups/anna")), usb_drive(8, None)],
            ),
            destination_group(1, "NAS renamed", vec![usb_drive(7, None)]),
        )
        .await;
    }

    #[tokio::test]
    async fn should_satisfy_the_repository_contract_for_plans() {
        let weekly = Schedule::Weekly {
            weekdays: Weekdays::new([Weekday::Monday, Weekday::Saturday]).unwrap(),
            time_of_day: time(7, 45, 0, 0),
        };
        let every_six_hours = Schedule::EveryNumberOfHours {
            hours: NonZeroU8::new(6).unwrap(),
        };
        let daily = Schedule::Daily {
            time_of_day: time(22, 0, 0, 0),
        };
        check_repository_contract(
            database,
            plan(1, "Weekly", Some(weekly), true),
            plan(2, "Every six hours", Some(every_six_hours), false),
            plan(1, "Daily", Some(daily), false),
        )
        .await;
        check_repository_contract(
            database,
            plan(1, "Manual only", None, true),
            plan(2, "Other", None, true),
            plan(1, "Manual only renamed", None, true),
        )
        .await;
        let mut asks_first = plan(1, "Stick", None, true);
        asks_first.change_usb_trigger_mode(UsbTriggerMode::AskFirst);
        check_repository_contract(
            database,
            plan(1, "Stick", None, true),
            plan(2, "Other", None, true),
            asks_first,
        )
        .await;
    }

    #[tokio::test]
    async fn should_satisfy_the_repository_contract_for_usb_devices() {
        check_repository_contract(
            database,
            usb_device(1, "Blue stick"),
            usb_device(2, "Red drive"),
            usb_device(1, "Photos stick"),
        )
        .await;
    }

    #[tokio::test]
    async fn should_report_stored_data_that_breaks_domain_rules_as_corrupt() {
        let database = database().await;
        let id = Uuid::from_u128(1);
        let document = format!(r#"{{"id":"{id}","name":"  ","source_folders":["/home/anna"]}}"#);
        sqlx::query("INSERT INTO source_groups (id, document) VALUES (?, ?)")
            .bind(id.to_string())
            .bind(document)
            .execute(&database.pool)
            .await
            .unwrap();

        let result = Repository::<SourceGroup>::find(&database, SourceGroupId::from_uuid(id)).await;

        assert!(
            matches!(result, Err(RepositoryError::Corrupt(_))),
            "{result:?}"
        );
    }

    #[tokio::test]
    async fn should_start_at_once_for_plans_stored_without_a_usb_trigger_mode() {
        let database = database().await;
        let id = Uuid::from_u128(1);
        let document = format!(
            r#"{{"id":"{id}","name":"Daily","source_group_id":"{source}","destination_group_id":"{destination}","schedule":null,"versions_to_keep":3,"is_enabled":true}}"#,
            source = Uuid::from_u128(10),
            destination = Uuid::from_u128(20),
        );
        sqlx::query("INSERT INTO plans (id, document) VALUES (?, ?)")
            .bind(id.to_string())
            .bind(document)
            .execute(&database.pool)
            .await
            .unwrap();

        let plan = Repository::<BackupPlan>::find(&database, BackupPlanId::from_uuid(id))
            .await
            .unwrap()
            .unwrap();

        assert_eq!(plan.usb_trigger_mode(), UsbTriggerMode::StartAtOnce);
    }
}
