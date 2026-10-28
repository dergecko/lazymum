//! Telling the user interface when another computer's backup starts or stops waiting to be synced.

use super::*;

const DESKTOP_SNAPSHOT: &str = "2026-05-12T09-30-00+0200";

fn is_waiting_sync_change(event: &Event) -> bool {
    matches!(event, Event::WaitingSyncChanged { .. })
}

/// Moves the clock on a second at a time and returns the events published meanwhile.
async fn advance_by(fixture: &mut Fixture, seconds: u32) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..seconds {
        fixture.ports.clock.advance(SignedDuration::from_secs(1));
        while let Ok(Ok(event)) =
            tokio::time::timeout(Duration::from_millis(10), fixture.events.recv()).await
        {
            events.push(event);
        }
    }
    events
}

#[tokio::test]
async fn should_tell_when_another_computer_backed_up_while_the_app_is_open() {
    let mut fixture = Fixture::new();
    let plan_id = fixture.create_plan("Photos").await;
    fixture.published_events();

    add_desktop_backup(&fixture.ports, plan_id, DESKTOP_SNAPSHOT);
    let events = advance_until(&mut fixture, is_waiting_sync_change).await;

    let Some(Event::WaitingSyncChanged {
        plan_id: changed_plan_id,
        waiting_sync: Some(waiting),
    }) = events.last()
    else {
        panic!("no waiting sync among {events:?}");
    };
    assert_eq!(*changed_plan_id, plan_id);
    assert_eq!(waiting.computer_name, "desktop");
}

#[tokio::test]
async fn should_not_look_before_the_first_interval() {
    let mut fixture = Fixture::new();
    let plan_id = fixture.create_plan("Photos").await;
    add_desktop_backup(&fixture.ports, plan_id, DESKTOP_SNAPSHOT);

    let events = advance_by(&mut fixture, 29).await;

    assert!(!events.iter().any(is_waiting_sync_change), "{events:?}");
}

#[tokio::test]
async fn should_stay_quiet_about_a_plan_without_waiting_sync() {
    let mut fixture = Fixture::new();
    fixture.create_plan("Photos").await;

    let events = advance_by(&mut fixture, 70).await;

    assert!(!events.iter().any(is_waiting_sync_change), "{events:?}");
}

#[tokio::test]
async fn should_tell_a_change_only_once() {
    let mut fixture = Fixture::new();
    let plan_id = fixture.create_plan("Photos").await;
    add_desktop_backup(&fixture.ports, plan_id, DESKTOP_SNAPSHOT);
    advance_until(&mut fixture, is_waiting_sync_change).await;

    let events = advance_by(&mut fixture, 70).await;

    assert!(!events.iter().any(is_waiting_sync_change), "{events:?}");
}

#[tokio::test]
async fn should_stop_telling_once_the_sync_is_done() {
    let mut fixture = Fixture::new();
    let plan_id = fixture.create_plan("Photos").await;
    add_desktop_backup(&fixture.ports, plan_id, DESKTOP_SNAPSHOT);
    advance_until(&mut fixture, is_waiting_sync_change).await;

    fixture
        .command(Command::SyncPlanNow { plan_id })
        .await
        .unwrap();
    fixture.events_until_run_finished(plan_id).await;
    let events = advance_until(&mut fixture, is_waiting_sync_change).await;

    assert_eq!(
        events.last(),
        Some(&Event::WaitingSyncChanged {
            plan_id,
            waiting_sync: None
        })
    );
}
