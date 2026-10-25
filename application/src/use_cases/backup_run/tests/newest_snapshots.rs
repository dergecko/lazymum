//! Finding the newest snapshot on each destination, for opening it in a file manager.

use super::*;

#[tokio::test]
async fn should_find_the_newest_finished_snapshot_on_each_destination() {
    let fixture = Fixture::new();
    let plan = fixture
        .store_plan(&["/home/anna"], &["/mnt/nas", "/mnt/usb"], 3)
        .await;
    for snapshot in [
        "2026-05-10T10-00-00+0200",
        "2026-05-11T10-00-00+0200",
        &unfinished(UNFINISHED_NAME),
    ] {
        fixture.add_snapshot_file("/mnt/nas", plan, snapshot, "/home/anna/a.txt", b"a", 10);
    }

    let folders = fixture.backup_run.newest_snapshots(plan).await.unwrap();

    let newest = fixture
        .plan_folder("/mnt/nas", plan)
        .join(&relative_path("2026-05-11T10-00-00+0200"));
    assert_eq!(
        folders,
        vec![
            NewestSnapshot {
                destination: Destination::LocalFolder {
                    path: absolute_path("/mnt/nas"),
                },
                is_reachable: true,
                snapshot_folder: Some(newest),
            },
            NewestSnapshot {
                destination: Destination::LocalFolder {
                    path: absolute_path("/mnt/usb"),
                },
                is_reachable: true,
                snapshot_folder: None,
            },
        ]
    );
}

#[tokio::test]
async fn should_report_a_destination_that_is_not_available() {
    let fixture = Fixture::new();
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/gone"], 3).await;

    let folders = fixture.backup_run.newest_snapshots(plan).await.unwrap();

    assert!(!folders[0].is_reachable);
    assert_eq!(folders[0].snapshot_folder, None);
}

#[tokio::test]
async fn should_keep_stale_unfinished_snapshots_when_only_looking() {
    let fixture = Fixture::new();
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let stale = unfinished("2026-05-09T10-00-00+0200");
    for snapshot in ["2026-05-11T10-00-00+0200", &stale] {
        fixture.add_snapshot_file("/mnt/nas", plan, snapshot, "/home/anna/a.txt", b"a", 10);
    }

    fixture.backup_run.newest_snapshots(plan).await.unwrap();

    assert!(
        fixture
            .snapshot_names("/mnt/nas", plan)
            .await
            .contains(&stale)
    );
}

#[tokio::test]
async fn should_refuse_to_look_for_the_folders_of_an_unknown_plan() {
    let fixture = Fixture::new();

    let result = fixture
        .backup_run
        .newest_snapshots(BackupPlanId::from_uuid(Uuid::from_u128(999)))
        .await;

    assert_eq!(result, Err(BackupRunError::NotFound(EntityKind::Plan)));
}

#[tokio::test]
async fn should_create_no_plan_folder_when_only_looking() {
    let fixture = Fixture::new();
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;

    let folders = fixture.backup_run.newest_snapshots(plan).await.unwrap();

    assert_eq!(folders[0].snapshot_folder, None);
    assert_eq!(
        fixture
            .ports
            .file_system
            .list_directory_names(&absolute_path("/mnt/nas"))
            .await
            .unwrap(),
        Vec::<String>::new()
    );
}
