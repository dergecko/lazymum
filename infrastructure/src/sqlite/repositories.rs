//! The repository ports, implemented on the document tables.

use std::future::Future;

use application::ports::repository::{Aggregate, Repository, RepositoryError};
use domain::configuration::backup_place::BackupPlace;
use domain::configuration::backup_plan::BackupPlan;

use super::documents::{BackupPlaceDocument, Document, PlanDocument};
use super::{OrRepositoryError, SqliteDatabase};

/// Implements [`Repository`] for an aggregate stored as a document, given the table's statements.
///
/// The statements are literals so sqlx checks them against the schema at compile time.
/// A table with more columns than the document passes `save_with`, a function writing them all.
macro_rules! document_repository {
    (
        $aggregate:ty,
        $document:ty,
        find: $find:literal,
        list: $list:literal,
        save: $save:literal,
        delete: $delete:literal $(,)?
    ) => {
        $crate::sqlite::repositories::document_repository!(
            $aggregate,
            $document,
            find: $find,
            list: $list,
            save_with: |database, aggregate| {
                let id = Aggregate::id(aggregate).to_string();
                let document = serde_json::to_string(&<$document>::from_aggregate(aggregate));
                async move {
                    let document = document.or_repository_error()?;
                    sqlx::query!($save, id, document)
                        .execute(&database.pool)
                        .await
                        .or_repository_error()?;
                    Ok(())
                }
            },
            delete: $delete,
        );
    };
    (
        $aggregate:ty,
        $document:ty,
        find: $find:literal,
        list: $list:literal,
        save_with: |$database:ident, $saved:ident| $save:expr,
        delete: $delete:literal $(,)?
    ) => {
        impl Repository<$aggregate> for SqliteDatabase {
            fn save(
                &self,
                $saved: &$aggregate,
            ) -> impl Future<Output = Result<(), RepositoryError>> + Send {
                let $database = self;
                $save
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
                        .or_repository_error()?;
                    read_optional_document::<$document>(document)
                }
            }

            fn list(
                &self,
            ) -> impl Future<Output = Result<Vec<$aggregate>, RepositoryError>> + Send {
                async move {
                    let documents = sqlx::query_scalar!($list)
                        .fetch_all(&self.pool)
                        .await
                        .or_repository_error()?;
                    read_documents::<$document>(&documents)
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
                        .or_repository_error()?;
                    Ok(())
                }
            }
        }
    };
}

pub(super) use document_repository;

/// Parses a stored document and rebuilds the aggregate through the domain's rules.
pub(super) fn read_document<D: Document>(text: &str) -> Result<D::Aggregate, RepositoryError> {
    let document: D = serde_json::from_str(text).or_repository_error()?;
    document
        .into_aggregate()
        .map_err(|error| RepositoryError::Corrupt(error.to_string()))
}

/// Rebuilds every aggregate of the stored documents.
pub(super) fn read_documents<D: Document>(
    texts: &[String],
) -> Result<Vec<D::Aggregate>, RepositoryError> {
    texts.iter().map(|text| read_document::<D>(text)).collect()
}

/// Rebuilds the aggregate of a document that may not be stored.
pub(super) fn read_optional_document<D: Document>(
    text: Option<String>,
) -> Result<Option<D::Aggregate>, RepositoryError> {
    text.map(|text| read_document::<D>(&text)).transpose()
}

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
    BackupPlace,
    BackupPlaceDocument,
    find: "SELECT document FROM backup_places WHERE id = ?",
    list: "SELECT document FROM backup_places",
    save: "INSERT INTO backup_places (id, document) VALUES (?, ?)
           ON CONFLICT (id) DO UPDATE SET document = excluded.document",
    delete: "DELETE FROM backup_places WHERE id = ?",
);

#[cfg(test)]
mod tests {
    use application::testing::paths::absolute_path;
    use application::testing::repository_contract::check_repository_contract;
    use std::num::NonZeroU8;

    use domain::configuration::backup_place::PlaceKind;
    use domain::configuration::backup_plan::{PlanSettings, UsbTriggerMode};
    use domain::configuration::destinations::{Destination, Destinations};
    use domain::configuration::retention_policy::RetentionPolicy;
    use domain::configuration::schedule::{Schedule, Weekdays};
    use domain::configuration::sources::{Source, SourceName, Sources};
    use domain::ids::{BackupPlaceId, BackupPlanId};
    use domain::name::Name;
    use domain::relative_path::RelativePath;
    use jiff::civil::{Weekday, time};
    use uuid::Uuid;

    use super::*;
    use application::testing::places::folder_destination;

    async fn database() -> SqliteDatabase {
        SqliteDatabase::in_memory().await.unwrap()
    }

    fn usb_drive(device: u128, subfolder: Option<&str>) -> Destination {
        Destination {
            place_id: BackupPlaceId::from_uuid(Uuid::from_u128(device)),
            subfolder: subfolder.map(|subfolder| RelativePath::new(subfolder).unwrap()),
        }
    }

    fn plan(id: u128, name: &str, schedule: Option<Schedule>, is_enabled: bool) -> BackupPlan {
        let mut plan = BackupPlan::new(
            BackupPlanId::from_uuid(Uuid::from_u128(id)),
            Name::new(name).unwrap(),
            Sources::new(vec![absolute_path("/home/anna")]).unwrap(),
            Destinations::new(vec![folder_destination("/mnt/nas")]).unwrap(),
            PlanSettings {
                schedule,
                retention_policy: RetentionPolicy::new(NonZeroU8::new(4).unwrap()),
                usb_trigger_mode: UsbTriggerMode::StartAtOnce,
            },
        );
        if !is_enabled {
            plan.disable();
        }
        plan
    }

    fn place(id: u128, name: &str, kind: PlaceKind) -> BackupPlace {
        BackupPlace::new(
            BackupPlaceId::from_uuid(Uuid::from_u128(id)),
            Name::new(name).unwrap(),
            kind,
        )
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
        asks_first.change_settings(PlanSettings {
            usb_trigger_mode: UsbTriggerMode::AskFirst,
            ..asks_first.settings().clone()
        });
        asks_first.change_sources(
            Sources::new(vec![
                absolute_path("/home/anna/photos"),
                absolute_path("/mnt/old/photos"),
            ])
            .unwrap(),
        );
        asks_first.change_destinations(
            Destinations::new(vec![usb_drive(7, Some("backups/anna")), usb_drive(8, None)])
                .unwrap(),
        );
        check_repository_contract(
            database,
            plan(1, "Stick", None, true),
            plan(2, "Other", None, true),
            asks_first,
        )
        .await;
    }

    #[tokio::test]
    async fn should_satisfy_the_repository_contract_for_backup_places() {
        check_repository_contract(
            database,
            place(1, "Blue stick", PlaceKind::UsbDrive),
            place(
                2,
                "NAS",
                PlaceKind::Folder {
                    path: absolute_path("/mnt/nas"),
                },
            ),
            place(1, "Photos stick", PlaceKind::UsbDrive),
        )
        .await;
    }

    #[tokio::test]
    async fn should_keep_a_source_name_that_differs_from_its_folder() {
        let database = database().await;
        let mut stored = plan(1, "Photos", None, true);
        stored.change_sources(
            Sources::with_names(vec![Source {
                name: SourceName::new("Pictures").unwrap(),
                folder: absolute_path("/home/anna/photos"),
            }])
            .unwrap(),
        );

        Repository::<BackupPlan>::save(&database, &stored)
            .await
            .unwrap();

        let found = Repository::<BackupPlan>::find(&database, stored.id()).await;

        assert_eq!(found.unwrap(), Some(stored));
    }

    #[tokio::test]
    async fn should_report_stored_data_that_breaks_domain_rules_as_corrupt() {
        let database = database().await;
        let id = Uuid::from_u128(1);
        let document = format!(
            r#"{{"id":"{id}","name":"Daily","sources":[],"destinations":[],"schedule":null,"versions_to_keep":3,"is_enabled":true,"usb_trigger_mode":"StartAtOnce"}}"#
        );
        sqlx::query("INSERT INTO plans (id, document) VALUES (?, ?)")
            .bind(id.to_string())
            .bind(document)
            .execute(&database.pool)
            .await
            .unwrap();

        let result = Repository::<BackupPlan>::find(&database, BackupPlanId::from_uuid(id)).await;

        assert!(
            matches!(result, Err(RepositoryError::Corrupt(_))),
            "{result:?}"
        );
    }
}
