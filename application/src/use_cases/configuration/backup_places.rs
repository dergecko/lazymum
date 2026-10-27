//! Use cases for backup places: adding folders, renaming, moving folders and deleting places.

use domain::absolute_path::AbsolutePath;
use domain::configuration::backup_place::{BackupPlace, PlaceKind};
use domain::configuration::backup_plan::{BackupPlan, check_destinations_outside_sources};
use domain::ids::BackupPlaceId;
use domain::name::Name;

use super::{Configuration, ConfigurationError, ensure_name_is_free};
use crate::ports::Ports;
use crate::ports::id_generator::IdGenerator;
use crate::ports::repository::Repository;
use crate::use_cases::{EntityKind, find_existing};

impl<P: Ports> Configuration<P> {
    /// Saves a folder as a backup place, unless another place has the name or the folder is saved already.
    pub async fn add_folder_place(
        &self,
        name: Name,
        path: AbsolutePath,
    ) -> Result<BackupPlaceId, ConfigurationError> {
        ensure_name_is_free(self.ports.backup_places(), &name, None).await?;
        self.ensure_folder_is_not_saved(&path, None).await?;
        let place = BackupPlace::new(
            BackupPlaceId::from_uuid(self.ports.id_generator().new_uuid()),
            name,
            PlaceKind::Folder { path },
        );
        self.ports.backup_places().save(&place).await?;
        Ok(place.id())
    }

    /// Renames a backup place, unless another place has the name.
    pub async fn rename_place(
        &self,
        id: BackupPlaceId,
        name: Name,
    ) -> Result<(), ConfigurationError> {
        let mut place =
            find_existing(self.ports.backup_places(), id, EntityKind::BackupPlace).await?;
        ensure_name_is_free(self.ports.backup_places(), &name, Some(id)).await?;
        place.rename(name);
        self.ports.backup_places().save(&place).await?;
        Ok(())
    }

    /// Points a folder place at another folder. The plans backing up there follow and are checked again.
    pub async fn move_folder_place(
        &self,
        id: BackupPlaceId,
        path: AbsolutePath,
    ) -> Result<(), ConfigurationError> {
        let mut place =
            find_existing(self.ports.backup_places(), id, EntityKind::BackupPlace).await?;
        self.ensure_folder_is_not_saved(&path, Some(id)).await?;
        place.move_to(path)?;
        for plan in self.plans_backing_up_into(id).await? {
            let source_group = find_existing(
                self.ports.source_groups(),
                plan.source_group_id(),
                EntityKind::SourceGroup,
            )
            .await?;
            let destination_group = find_existing(
                self.ports.destination_groups(),
                plan.destination_group_id(),
                EntityKind::DestinationGroup,
            )
            .await?;
            let local_folders = self
                .local_folders_of(&destination_group, std::slice::from_ref(&place))
                .await?;
            check_destinations_outside_sources(&source_group, &local_folders)?;
        }
        self.ports.backup_places().save(&place).await?;
        Ok(())
    }

    /// Deletes a backup place no plan backs up to. Backups already in it stay where they are.
    pub async fn delete_place(&self, id: BackupPlaceId) -> Result<(), ConfigurationError> {
        find_existing(self.ports.backup_places(), id, EntityKind::BackupPlace).await?;
        let using_plans = self.plans_backing_up_into(id).await?;
        if !using_plans.is_empty() {
            return Err(ConfigurationError::in_use_by(&using_plans));
        }
        self.ports.backup_places().delete(id).await?;
        Ok(())
    }

    /// The plans with a destination in the place.
    async fn plans_backing_up_into(
        &self,
        id: BackupPlaceId,
    ) -> Result<Vec<BackupPlan>, ConfigurationError> {
        let destination_groups = self.ports.destination_groups().list().await?;
        Ok(self
            .plans_matching(|plan| {
                destination_groups.iter().any(|group| {
                    group.id() == plan.destination_group_id() && group.targets_place(id)
                })
            })
            .await?)
    }

    /// Fails when a place other than `except` is the folder `path` already.
    async fn ensure_folder_is_not_saved(
        &self,
        path: &AbsolutePath,
        except: Option<BackupPlaceId>,
    ) -> Result<(), ConfigurationError> {
        let kind = PlaceKind::Folder { path: path.clone() };
        let is_saved = self
            .ports
            .backup_places()
            .list()
            .await?
            .iter()
            .any(|place| Some(place.id()) != except && place.kind() == &kind);
        if is_saved {
            return Err(ConfigurationError::FolderAlreadySaved(path.clone()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use domain::configuration::backup_place::{BackupPlace, BackupPlaceError, PlaceKind};
    use domain::configuration::backup_plan::DestinationInsideSource;
    use domain::ids::BackupPlaceId;

    use crate::ports::repository::Repository;
    use crate::testing::paths::absolute_path;
    use crate::testing::places::{drive_place, folder_place, folder_place_id};
    use crate::use_cases::EntityKind;
    use crate::use_cases::configuration::ConfigurationError;
    use crate::use_cases::configuration::test_support::{Fixture, name};

    async fn stored_place(fixture: &Fixture, id: BackupPlaceId) -> BackupPlace {
        fixture
            .ports
            .backup_places
            .find(id)
            .await
            .unwrap()
            .expect("the place is stored")
    }

    /// The plan "Daily" backing up `/home/anna` into the folder place for `/mnt/nas`.
    async fn plan_backing_up_to_the_nas(fixture: &Fixture) {
        let source_group = fixture
            .store_source_group(100, "Home", &["/home/anna"])
            .await;
        let destination_group = fixture
            .store_destination_group(200, "NAS", &["/mnt/nas"])
            .await;
        fixture
            .store_plan(300, "Daily", source_group, destination_group)
            .await;
    }

    #[tokio::test]
    async fn should_add_a_folder_place() {
        let fixture = Fixture::new();

        let id = fixture
            .configuration
            .add_folder_place(name("NAS"), absolute_path("/mnt/nas"))
            .await
            .unwrap();

        let place = stored_place(&fixture, id).await;
        assert_eq!(place.name(), &name("NAS"));
        assert_eq!(
            place.kind(),
            &PlaceKind::Folder {
                path: absolute_path("/mnt/nas")
            }
        );
    }

    #[tokio::test]
    async fn should_refuse_a_folder_that_is_saved_already() {
        let fixture = Fixture::new();
        fixture.store_folder_places(&["/mnt/nas"]).await;

        let result = fixture
            .configuration
            .add_folder_place(name("Server"), absolute_path("/mnt/nas"))
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::FolderAlreadySaved(absolute_path(
                "/mnt/nas"
            )))
        );
    }

    #[tokio::test]
    async fn should_refuse_a_name_another_place_has() {
        let fixture = Fixture::new();
        fixture
            .ports
            .backup_places
            .save(&drive_place(7))
            .await
            .unwrap();

        let result = fixture
            .configuration
            .add_folder_place(name("drive 7"), absolute_path("/mnt/nas"))
            .await;

        assert_eq!(result, Err(ConfigurationError::NameTaken(name("drive 7"))));
    }

    #[tokio::test]
    async fn should_rename_a_place() {
        let fixture = Fixture::new();
        fixture
            .ports
            .backup_places
            .save(&drive_place(7))
            .await
            .unwrap();
        let id = drive_place(7).id();

        fixture
            .configuration
            .rename_place(id, name("Blue stick"))
            .await
            .unwrap();

        assert_eq!(stored_place(&fixture, id).await.name(), &name("Blue stick"));
    }

    #[tokio::test]
    async fn should_move_a_folder_place_so_its_plans_follow() {
        let fixture = Fixture::new();
        plan_backing_up_to_the_nas(&fixture).await;
        let id = folder_place_id("/mnt/nas");

        fixture
            .configuration
            .move_folder_place(id, absolute_path("/mnt/backups"))
            .await
            .unwrap();

        assert_eq!(
            stored_place(&fixture, id).await.kind(),
            &PlaceKind::Folder {
                path: absolute_path("/mnt/backups")
            }
        );
    }

    #[tokio::test]
    async fn should_refuse_to_move_a_folder_place_into_a_folder_a_plan_backs_up() {
        let fixture = Fixture::new();
        plan_backing_up_to_the_nas(&fixture).await;
        let id = folder_place_id("/mnt/nas");

        let result = fixture
            .configuration
            .move_folder_place(id, absolute_path("/home/anna/backups"))
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::DestinationInsideSource(
                DestinationInsideSource {
                    destination: absolute_path("/home/anna/backups"),
                    source_folder: absolute_path("/home/anna"),
                }
            ))
        );
        assert_eq!(stored_place(&fixture, id).await, folder_place("/mnt/nas"));
    }

    #[tokio::test]
    async fn should_refuse_to_move_a_folder_place_onto_another_saved_folder() {
        let fixture = Fixture::new();
        fixture.store_folder_places(&["/mnt/nas", "/mnt/usb"]).await;

        let result = fixture
            .configuration
            .move_folder_place(folder_place_id("/mnt/nas"), absolute_path("/mnt/usb"))
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::FolderAlreadySaved(absolute_path(
                "/mnt/usb"
            )))
        );
    }

    #[tokio::test]
    async fn should_refuse_to_move_a_drive() {
        let fixture = Fixture::new();
        fixture
            .ports
            .backup_places
            .save(&drive_place(7))
            .await
            .unwrap();

        let result = fixture
            .configuration
            .move_folder_place(drive_place(7).id(), absolute_path("/mnt/usb"))
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::InvalidBackupPlace(
                BackupPlaceError::NotAFolder
            ))
        );
    }

    #[tokio::test]
    async fn should_delete_a_place_no_plan_uses() {
        let fixture = Fixture::new();
        fixture.store_folder_places(&["/mnt/nas"]).await;

        fixture
            .configuration
            .delete_place(folder_place_id("/mnt/nas"))
            .await
            .unwrap();

        assert_eq!(
            fixture.ports.backup_places.list().await.unwrap(),
            Vec::new()
        );
    }

    #[tokio::test]
    async fn should_refuse_to_delete_a_place_a_plan_backs_up_to() {
        let fixture = Fixture::new();
        plan_backing_up_to_the_nas(&fixture).await;

        let result = fixture
            .configuration
            .delete_place(folder_place_id("/mnt/nas"))
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::InUse {
                plan_names: vec![name("Daily")]
            })
        );
    }

    #[tokio::test]
    async fn should_refuse_to_change_a_place_that_does_not_exist() {
        let fixture = Fixture::new();

        let result = fixture
            .configuration
            .rename_place(folder_place_id("/mnt/nas"), name("NAS"))
            .await;

        assert_eq!(
            result,
            Err(ConfigurationError::NotFound(EntityKind::BackupPlace))
        );
    }
}
