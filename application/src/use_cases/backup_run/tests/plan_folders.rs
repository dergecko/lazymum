//! Plan folders named after the plan and found by their marker.

use test_case::test_case;

use super::*;

async fn backups_folder_names(fixture: &Fixture) -> Vec<String> {
    fixture
        .ports
        .file_system
        .list_directory_names(&absolute_path("/mnt/nas/lazymum"))
        .await
        .unwrap_or_default()
}

fn marker_in(fixture: &Fixture, plan_folder: &str) -> Option<PlanMarker> {
    let plan_folder = absolute_path(&format!("/mnt/nas/lazymum/{plan_folder}"));
    fixture.ports.file_system.plan_marker(&plan_folder)
}

#[tokio::test]
async fn should_create_the_plan_folder_named_after_the_plan_with_its_marker() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;

    fixture.run(plan).await;

    assert_eq!(backups_folder_names(&fixture).await, vec!["Daily"]);
    assert_eq!(marker_in(&fixture, "Daily"), Some(daily_marker(plan)));
    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec![FIRST_SNAPSHOT]
    );
}

#[tokio::test]
async fn should_rename_the_plan_folder_and_keep_building_on_its_snapshots() {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    let old_folder = absolute_path("/mnt/nas/lazymum/Old name");
    let earlier_file = old_folder
        .join(&relative_path("2026-05-11T10-00-00+0200"))
        .join(&stored_as("/home/anna/a.txt"));
    fixture
        .ports
        .file_system
        .add_file(&earlier_file, b"a", at_second(10));
    fixture
        .ports
        .file_system
        .add_plan_marker(&old_folder, daily_marker(plan));

    fixture.run(plan).await;

    assert_eq!(backups_folder_names(&fixture).await, vec!["Daily"]);
    assert_eq!(
        fixture.snapshot_names("/mnt/nas", plan).await,
        vec!["2026-05-11T10-00-00+0200", FIRST_SNAPSHOT]
    );
    assert!(fixture.ports.file_system.are_hard_linked(
        &fixture.snapshot_file(
            "/mnt/nas",
            plan,
            "2026-05-11T10-00-00+0200",
            "/home/anna/a.txt"
        ),
        &fixture.snapshot_file("/mnt/nas", plan, FIRST_SNAPSHOT, "/home/anna/a.txt"),
    ));
}

#[test_case(None ; "a folder without a marker")]
#[test_case(Some(daily_marker(BackupPlanId::from_uuid(Uuid::from_u128(999)))) ; "the folder of another plan")]
#[tokio::test]
async fn should_number_the_plan_folder_when_its_name_belongs_to_something_else(
    other_marker: Option<PlanMarker>,
) {
    let fixture = Fixture::new();
    fixture.add_source_file("/home/anna/a.txt", b"a", 10);
    let plan = fixture.store_plan(&["/home/anna"], &["/mnt/nas"], 3).await;
    fixture
        .ports
        .file_system
        .add_directory(&absolute_path("/mnt/nas/lazymum/Daily"));
    if let Some(other_marker) = other_marker.clone() {
        fixture
            .ports
            .file_system
            .add_plan_marker(&absolute_path("/mnt/nas/lazymum/Daily"), other_marker);
    }

    fixture.run(plan).await;

    assert_eq!(
        backups_folder_names(&fixture).await,
        vec!["Daily", "Daily 2"]
    );
    assert_eq!(marker_in(&fixture, "Daily 2"), Some(daily_marker(plan)));
    assert_eq!(
        marker_in(&fixture, "Daily"),
        other_marker,
        "the other folder is left alone"
    );
}
