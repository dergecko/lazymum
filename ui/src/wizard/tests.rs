use test_case::test_case;

use super::*;

fn wizard_with_folders() -> Wizard {
    let mut wizard = Wizard::default();
    wizard.add_source_folder(PathBuf::from("/home/anna/Documents"));
    wizard.add_destination(PathBuf::from("/mnt/nas"));
    wizard
}

fn at_step(step: WizardStep) -> Wizard {
    Wizard {
        step,
        ..wizard_with_folders()
    }
}

#[test]
fn should_start_at_the_folders_with_a_manual_schedule_and_three_versions() {
    let wizard = Wizard::default();

    assert_eq!(wizard.step, WizardStep::SourceFolders);
    assert_eq!(wizard.schedule_choice, ScheduleChoice::Manual);
    assert_eq!(wizard.versions_to_keep, 3);
}

#[test]
fn should_list_each_folder_only_once() {
    let mut wizard = Wizard::default();

    wizard.add_source_folder(PathBuf::from("/home/anna"));
    wizard.add_source_folder(PathBuf::from("/home/anna"));

    assert_eq!(wizard.source_folders, vec![PathBuf::from("/home/anna")]);
}

#[test]
fn should_not_go_on_without_a_folder_to_back_up() {
    let mut wizard = Wizard::default();

    wizard.next();

    assert!(!wizard.can_go_next());
    assert_eq!(wizard.step, WizardStep::SourceFolders);
}

#[test]
fn should_walk_through_all_steps_and_back() {
    let mut wizard = wizard_with_folders();

    for expected in [
        WizardStep::Destinations,
        WizardStep::Schedule,
        WizardStep::VersionsToKeep,
        WizardStep::Summary,
    ] {
        wizard.next();
        assert_eq!(wizard.step, expected);
    }
    wizard.back();

    assert_eq!(wizard.step, WizardStep::VersionsToKeep);
}

#[test]
fn should_stay_at_the_first_step_when_going_back() {
    let mut wizard = Wizard::default();

    wizard.back();

    assert_eq!(wizard.step, WizardStep::SourceFolders);
}

#[test_case(Wizard { destinations: Vec::new(), ..at_step(WizardStep::Destinations) } ; "no destination")]
#[test_case(Wizard { schedule_choice: ScheduleChoice::Weekly, weekdays: Vec::new(), ..at_step(WizardStep::Schedule) } ; "weekly without weekdays")]
#[test_case(Wizard { schedule_choice: ScheduleChoice::EveryNumberOfHours, hours: 0, ..at_step(WizardStep::Schedule) } ; "zero hours")]
#[test_case(Wizard { versions_to_keep: 0, ..at_step(WizardStep::VersionsToKeep) } ; "zero versions")]
#[test_case(Wizard { versions_to_keep: MAXIMUM_VERSIONS_TO_KEEP + 1, ..at_step(WizardStep::VersionsToKeep) } ; "too many versions")]
fn should_not_go_on_with_an_incomplete_step(wizard: Wizard) {
    assert!(!wizard.can_go_next());
}

#[test]
fn should_not_create_the_plan_without_a_name() {
    let mut wizard = at_step(WizardStep::Summary);

    wizard.set_name("   ".to_string());

    assert!(!wizard.can_go_next());
}

#[test]
fn should_not_create_the_plan_twice_while_waiting_for_the_engine() {
    let wizard = Wizard {
        is_creating: true,
        ..at_step(WizardStep::Summary)
    };

    assert!(!wizard.can_go_next());
}

#[test_case(&[], "" ; "no folders")]
#[test_case(&["/home/anna/Documents"], "Documents" ; "one folder")]
#[test_case(&["/home/anna/Documents", "/home/anna/Pictures"], "Documents and Pictures" ; "two folders")]
#[test_case(&["/home/anna/Documents", "/home/anna/Pictures", "/home/anna/Music"], "Documents, Pictures and Music" ; "three folders")]
fn should_suggest_a_name_from_the_folder_names(folders: &[&str], expected: &str) {
    let mut wizard = Wizard::default();
    for folder in folders {
        wizard.add_source_folder(PathBuf::from(folder));
    }

    assert_eq!(wizard.name(&Localization::default()), expected);
}

#[test]
fn should_keep_the_typed_name_when_folders_change() {
    let mut wizard = wizard_with_folders();
    wizard.set_name("Work".to_string());

    wizard.add_source_folder(PathBuf::from("/home/anna/Pictures"));

    assert_eq!(wizard.name(&Localization::default()), "Work");
}

#[test]
fn should_build_the_new_plan_from_everything_entered() {
    let mut wizard = wizard_with_folders();
    wizard.schedule_choice = ScheduleChoice::Weekly;
    wizard.weekdays = vec![WeekdayView::Saturday];
    wizard.time_of_day = TimeOfDayView {
        hour: 9,
        minute: 30,
    };
    wizard.versions_to_keep = 7;

    assert_eq!(
        wizard.new_plan(&Localization::default()),
        PlanWithGroupsView {
            name: "Documents".to_string(),
            source_folders: vec![PathBuf::from("/home/anna/Documents")],
            destinations: vec![DestinationView::LocalFolder {
                path: PathBuf::from("/mnt/nas")
            }],
            schedule: Some(ScheduleView::Weekly {
                weekdays: vec![WeekdayView::Saturday],
                time_of_day: TimeOfDayView {
                    hour: 9,
                    minute: 30
                },
            }),
            versions_to_keep: 7,
            usb_trigger_mode: UsbTriggerModeView::StartAtOnce,
            source_group_suffix: " (folders)".to_string(),
            destination_group_suffix: " (destinations)".to_string(),
        }
    );
}

#[test_case(ScheduleChoice::Manual, None ; "manual")]
#[test_case(ScheduleChoice::Daily, Some(ScheduleView::Daily { time_of_day: TimeOfDayView { hour: 8, minute: 0 } }) ; "daily")]
#[test_case(ScheduleChoice::EveryNumberOfHours, Some(ScheduleView::EveryNumberOfHours { hours: 6 }) ; "every number of hours")]
fn should_build_the_chosen_schedule(choice: ScheduleChoice, expected: Option<ScheduleView>) {
    let wizard = Wizard {
        schedule_choice: choice,
        ..wizard_with_folders()
    };

    assert_eq!(wizard.new_plan(&Localization::default()).schedule, expected);
}

#[test_case(RejectionReason::NestedSourceFolder { outer: "/home/anna".into(), inner: "/home/anna/Documents".into() }, WizardStep::SourceFolders ; "nested folder")]
#[test_case(RejectionReason::PathNotAbsolute { path: "/home/anna/Documents".into() }, WizardStep::SourceFolders ; "invalid source folder")]
#[test_case(RejectionReason::PathNotAbsolute { path: "/mnt/nas".into() }, WizardStep::Destinations ; "invalid destination folder")]
#[test_case(RejectionReason::DestinationInsideSource { destination: "/mnt/nas".into(), source_folder: "/mnt".into() }, WizardStep::Destinations ; "destination inside source")]
#[test_case(RejectionReason::NoWeekdaysSelected, WizardStep::Schedule ; "no weekdays")]
#[test_case(RejectionReason::ZeroVersionsToKeep, WizardStep::VersionsToKeep ; "zero versions")]
#[test_case(RejectionReason::NameTaken { name: "Documents".to_string() }, WizardStep::Summary ; "name taken")]
fn should_show_a_rejection_on_the_step_it_concerns(reason: RejectionReason, expected: WizardStep) {
    let mut wizard = Wizard {
        is_creating: true,
        ..at_step(WizardStep::Summary)
    };

    wizard.show_rejection(reason.clone());

    assert_eq!(wizard.step, expected);
    assert_eq!(wizard.rejection, Some(reason));
    assert!(!wizard.is_creating);
}

fn blue_stick() -> UsbDeviceView {
    UsbDeviceView {
        id: api::ids::DeviceId(uuid::Uuid::from_u128(7)),
        label: "Blue stick".to_string(),
    }
}

#[test]
fn should_go_on_with_only_a_drive_to_back_up_to() {
    let mut wizard = at_step(WizardStep::Destinations);
    wizard.destinations.clear();

    wizard.add_drive(blue_stick());

    assert!(wizard.can_go_next());
}

#[test]
fn should_offer_only_the_drives_not_chosen_yet() {
    let mut wizard = Wizard::default();
    let red_disk = UsbDeviceView {
        id: api::ids::DeviceId(uuid::Uuid::from_u128(8)),
        label: "Red disk".to_string(),
    };
    wizard.available_drives = vec![blue_stick(), red_disk.clone()];

    wizard.add_drive(blue_stick());
    wizard.add_drive(blue_stick());

    assert_eq!(wizard.drives.len(), 1);
    assert_eq!(wizard.drives[0].drive, blue_stick());
    assert_eq!(wizard.drives_to_add(), vec![red_disk]);
}

#[test]
fn should_send_drives_with_the_chosen_trigger_mode() {
    let mut wizard = wizard_with_folders();
    wizard.add_drive(blue_stick());
    wizard.usb_trigger_mode = UsbTriggerModeView::AskFirst;

    let new_plan = wizard.new_plan(&Localization::default());

    assert_eq!(
        new_plan.destinations,
        vec![
            DestinationView::LocalFolder {
                path: PathBuf::from("/mnt/nas")
            },
            DestinationView::UsbDrive {
                device_id: blue_stick().id,
                subfolder: None
            },
        ]
    );
    assert_eq!(new_plan.usb_trigger_mode, UsbTriggerModeView::AskFirst);
}

#[test]
fn should_start_at_once_when_a_drive_is_plugged_in_unless_told_otherwise() {
    assert_eq!(
        Wizard::default()
            .new_plan(&Localization::default())
            .usb_trigger_mode,
        UsbTriggerModeView::StartAtOnce
    );
}

#[test_case("", None ; "the drive itself")]
#[test_case("  Backups ", Some("Backups") ; "spaces around")]
#[test_case("Backups\\Photos", Some("Backups/Photos") ; "windows separators")]
#[test_case("/Backups/", Some("Backups") ; "slashes around")]
fn should_send_the_folder_on_the_drive(typed: &str, expected: Option<&str>) {
    let mut wizard = wizard_with_folders();
    wizard.add_drive(blue_stick());
    wizard.drives[0].subfolder = typed.to_string();

    let new_plan = wizard.new_plan(&Localization::default());

    assert_eq!(
        new_plan.destinations.last(),
        Some(&DestinationView::UsbDrive {
            device_id: blue_stick().id,
            subfolder: expected.map(str::to_string),
        })
    );
}

fn weekly_at_half_past_six() -> ScheduleView {
    ScheduleView::Weekly {
        weekdays: vec![WeekdayView::Monday, WeekdayView::Friday],
        time_of_day: TimeOfDayView {
            hour: 18,
            minute: 30,
        },
    }
}

fn settings(schedule: Option<ScheduleView>) -> PlanSettingsView {
    PlanSettingsView {
        name: "Photos".to_string(),
        source_group_id: api::ids::SourceGroupId(uuid::Uuid::from_u128(100)),
        destination_group_id: api::ids::DestinationGroupId(uuid::Uuid::from_u128(200)),
        schedule,
        versions_to_keep: 7,
        usb_trigger_mode: UsbTriggerModeView::AskFirst,
    }
}

fn plan_destinations() -> Vec<DestinationView> {
    vec![
        DestinationView::LocalFolder {
            path: PathBuf::from("/mnt/nas"),
        },
        DestinationView::UsbDrive {
            device_id: blue_stick().id,
            subfolder: Some("Backups".to_string()),
        },
    ]
}

fn wizard_from_plan(schedule: Option<ScheduleView>) -> Wizard {
    Wizard::from_plan(
        &settings(schedule),
        &[PathBuf::from("/home/anna/Pictures")],
        &plan_destinations(),
        vec![blue_stick()],
        &Localization::default(),
    )
}

#[test]
fn should_fill_the_form_with_the_plan() {
    let wizard = wizard_from_plan(Some(weekly_at_half_past_six()));

    assert_eq!(wizard.name(&Localization::default()), "Photos");
    assert_eq!(
        wizard.source_folders,
        vec![PathBuf::from("/home/anna/Pictures")]
    );
    assert_eq!(wizard.destinations, vec![PathBuf::from("/mnt/nas")]);
    assert_eq!(
        wizard.drives,
        vec![ChosenDrive {
            drive: blue_stick(),
            subfolder: "Backups".to_string(),
        }]
    );
    assert_eq!(wizard.available_drives, vec![blue_stick()]);
    assert_eq!(wizard.schedule_choice, ScheduleChoice::Weekly);
    assert_eq!(
        wizard.weekdays,
        vec![WeekdayView::Monday, WeekdayView::Friday]
    );
    assert_eq!(wizard.versions_to_keep, 7);
    assert_eq!(wizard.usb_trigger_mode, UsbTriggerModeView::AskFirst);
}

#[test_case(None ; "manual")]
#[test_case(Some(ScheduleView::Daily { time_of_day: TimeOfDayView { hour: 7, minute: 15 } }) ; "daily")]
#[test_case(Some(weekly_at_half_past_six()) ; "weekly")]
#[test_case(Some(ScheduleView::EveryNumberOfHours { hours: 4 }) ; "every few hours")]
fn should_send_the_plan_unchanged_when_nothing_was_edited(schedule: Option<ScheduleView>) {
    let wizard = wizard_from_plan(schedule.clone());

    let plan = wizard.new_plan(&Localization::default());

    assert_eq!(plan.name, "Photos");
    assert_eq!(
        plan.source_folders,
        vec![PathBuf::from("/home/anna/Pictures")]
    );
    assert_eq!(plan.destinations, plan_destinations());
    assert_eq!(plan.schedule, schedule);
    assert_eq!(plan.versions_to_keep, 7);
    assert_eq!(plan.usb_trigger_mode, UsbTriggerModeView::AskFirst);
}

#[test]
fn should_name_a_drive_that_is_no_longer_registered_after_its_kind() {
    let wizard = Wizard::from_plan(
        &settings(None),
        &[PathBuf::from("/home/anna/Pictures")],
        &plan_destinations(),
        Vec::new(),
        &Localization::default(),
    );

    assert_eq!(wizard.drives[0].drive.label, "USB drive");
}

#[test_case(wizard_from_plan(None), true ; "a complete plan")]
#[test_case(Wizard { source_folders: Vec::new(), ..wizard_from_plan(None) }, false ; "without folders")]
#[test_case(Wizard { destinations: Vec::new(), drives: Vec::new(), ..wizard_from_plan(None) }, false ; "without destinations")]
#[test_case(Wizard { schedule_choice: ScheduleChoice::Weekly, weekdays: Vec::new(), ..wizard_from_plan(None) }, false ; "weekly without days")]
#[test_case(Wizard { versions_to_keep: 0, ..wizard_from_plan(None) }, false ; "without versions")]
fn should_tell_whether_every_part_of_the_form_is_complete(wizard: Wizard, expected: bool) {
    assert_eq!(wizard.is_complete(), expected);
}

#[test]
fn should_not_be_complete_with_an_empty_name() {
    let mut wizard = wizard_from_plan(None);

    wizard.set_name("  ".to_string());

    assert!(!wizard.is_complete());
}
