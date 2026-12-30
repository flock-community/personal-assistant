//! The Calendars in the store and the Sync of a calendar Extension (ADR 0077), over a real database.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use pa_adapters::outbound::persistence::SqliteStore;
use pa_application::port::outbound::{
    Calendar, CalendarExtension, CalendarStore, EventChanges, EventFields, EventWindow, ExtensionDescription,
    ExtensionError, RegisteredCalendarExtension, RemoteCalendar, RemoteEvent,
};
use pa_application::service::{CalendarSync, StoredCalendars};
use pa_application::testing::SteppingClock;

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

const NOW: &str = "2026-12-07T10:00:00Z";

fn event(id: &str, title: &str, start: DateTime<Utc>) -> RemoteEvent {
    RemoteEvent {
        id: id.into(),
        title: title.into(),
        start,
        end: start + Duration::hours(1),
        all_day: false,
        location: None,
        notes: String::new(),
        series: None,
        original_start: None,
        version: None,
        attendees: Vec::new(),
    }
}

/// A calendar Extension whose calendars and answers the test sets, and that records each calendar it is asked about.
#[derive(Default)]
struct Scripted {
    calendars: Mutex<Vec<RemoteCalendar>>,
    /// The answer for a calendar id; an absent id fails.
    answers: Mutex<Vec<(String, Result<EventChanges, ExtensionError>)>>,
    asked: Mutex<Vec<(String, Option<String>)>>,
}

impl Scripted {
    fn calendar(&self, id: &str) {
        self.calendars.lock().unwrap().push(RemoteCalendar {
            id: id.into(),
            name: id.to_uppercase(),
            colour: None,
            writable: false,
        });
    }

    fn answer(&self, id: &str, answer: Result<EventChanges, ExtensionError>) {
        let mut answers = self.answers.lock().unwrap();
        answers.retain(|(known, _)| known != id);
        answers.push((id.into(), answer));
    }
}

#[async_trait]
impl CalendarExtension for Scripted {
    async fn calendars(&self) -> Result<Vec<RemoteCalendar>, ExtensionError> {
        Ok(self.calendars.lock().unwrap().clone())
    }

    async fn changes(
        &self,
        calendar: &str,
        since: Option<&str>,
        _: EventWindow,
    ) -> Result<EventChanges, ExtensionError> {
        self.asked.lock().unwrap().push((calendar.into(), since.map(str::to_string)));
        let answers = self.answers.lock().unwrap();
        let answer = answers.iter().find(|(id, _)| id == calendar).map(|(_, answer)| answer.clone());
        match answer {
            // An expired point is answered once; the read with no point gets everything.
            Some(Err(e)) if e.is_expired_point() && since.is_none() => {
                Ok(EventChanges { everything: true, ..EventChanges::default() })
            }
            Some(answer) => answer,
            None => Err(ExtensionError("no such calendar".into())),
        }
    }

    async fn create(&self, _: &str, _: &EventFields, _: &str) -> Result<RemoteEvent, ExtensionError> {
        Err(ExtensionError::read_only())
    }

    async fn change(
        &self,
        _: &str,
        _: &str,
        _: &EventFields,
        _: Option<&str>,
        _: &str,
    ) -> Result<Option<RemoteEvent>, ExtensionError> {
        Err(ExtensionError::read_only())
    }

    async fn delete(&self, _: &str, _: &str, _: Option<&str>, _: &str) -> Result<(), ExtensionError> {
        Err(ExtensionError::read_only())
    }
}

struct World {
    store: SqliteStore,
    first: Arc<Scripted>,
    second: Arc<Scripted>,
    sync: CalendarSync,
}

fn world() -> World {
    let store = SqliteStore::open_in_memory().unwrap();
    let first = Arc::new(Scripted::default());
    let second = Arc::new(Scripted::default());
    let registered = |id: &str, client: &Arc<Scripted>| RegisteredCalendarExtension {
        description: ExtensionDescription {
            id: id.into(),
            name: id.into(),
            no_credential: false,
            shared: false,
        },
        client: client.clone(),
    };
    let sync = CalendarSync::new(
        Arc::new(store.clone()),
        Arc::new(SteppingClock::starting_at(at(NOW))),
        vec![registered("first", &first), registered("second", &second)],
    );
    World { store, first, second, sync }
}

fn everything(events: Vec<RemoteEvent>) -> Result<EventChanges, ExtensionError> {
    Ok(EventChanges { events, everything: true, ..EventChanges::default() })
}

fn titles(store: &SqliteStore, assistant_only: bool) -> Vec<String> {
    store
        .events_between(at("2026-01-01T00:00:00Z"), at("2028-01-01T00:00:00Z"), assistant_only)
        .unwrap()
        .into_iter()
        .map(|e| e.title)
        .collect()
}

#[test]
fn a_new_database_has_the_local_calendar_personal() {
    let store = SqliteStore::open_in_memory().unwrap();
    let calendars = store.calendars().unwrap();
    assert_eq!(calendars.len(), 1);
    assert_eq!((calendars[0].name.as_str(), calendars[0].link.is_none()), ("Personal", true));
    assert!(calendars[0].assistant_reads && calendars[0].writable);
}

#[tokio::test]
async fn each_calendar_an_extension_lists_becomes_a_linked_calendar_with_its_events() {
    let w = world();
    w.first.calendar("work");
    w.first.calendar("home");
    w.first.answer("work", everything(vec![event("a", "Standup", at("2026-12-08T09:00:00Z"))]));
    w.first.answer("home", everything(vec![event("b", "Dentist", at("2026-12-09T15:00:00Z"))]));

    w.sync.run().await;

    let names: Vec<String> = w.store.calendars().unwrap().into_iter().map(|c| c.name).collect();
    assert_eq!(names, ["Personal", "HOME", "WORK"]);
    assert_eq!(titles(&w.store, false), ["Standup", "Dentist"]);
}

#[tokio::test]
async fn an_extension_is_asked_only_about_the_calendars_it_listed() {
    let w = world();
    w.first.calendar("work");
    w.second.calendar("family");
    w.first.answer("work", everything(Vec::new()));
    w.second.answer("family", everything(Vec::new()));

    w.sync.run().await;

    let asked = |s: &Scripted| s.asked.lock().unwrap().iter().map(|(id, _)| id.clone()).collect::<Vec<_>>();
    assert_eq!(asked(&w.first), ["work"]);
    assert_eq!(asked(&w.second), ["family"]);
}

#[tokio::test]
async fn a_read_of_everything_replaces_the_events_and_a_calendar_no_longer_listed_goes_with_its_events() {
    let w = world();
    w.first.calendar("work");
    w.first.calendar("old");
    w.first.answer(
        "work",
        everything(vec![
            event("a", "Standup", at("2026-12-08T09:00:00Z")),
            event("b", "Retro", at("2026-12-10T14:00:00Z")),
        ]),
    );
    w.first.answer("old", everything(vec![event("c", "Gone", at("2026-12-08T12:00:00Z"))]));
    w.sync.run().await;

    w.first.calendars.lock().unwrap().retain(|c| c.id == "work");
    w.first.answer("work", everything(vec![event("a", "Standup moved", at("2026-12-08T10:00:00Z"))]));
    w.sync.run().await;

    assert_eq!(titles(&w.store, false), ["Standup moved"]);
    assert_eq!(w.store.calendars().unwrap().len(), 2);
}

#[tokio::test]
async fn a_failed_read_keeps_the_events_of_the_last_read_that_worked() {
    let w = world();
    w.first.calendar("work");
    w.first.answer("work", everything(vec![event("a", "Standup", at("2026-12-08T09:00:00Z"))]));
    w.sync.run().await;

    w.first.answer("work", Err(ExtensionError("timed out".into())));
    w.sync.run().await;

    assert_eq!(titles(&w.store, false), ["Standup"]);
}

#[tokio::test]
async fn changes_since_a_point_apply_on_top_and_an_expired_point_reads_everything_again() {
    let w = world();
    w.first.calendar("work");
    w.first.answer(
        "work",
        Ok(EventChanges {
            events: vec![
                event("a", "Standup", at("2026-12-08T09:00:00Z")),
                event("b", "Retro", at("2026-12-10T14:00:00Z")),
            ],
            point: Some("p1".into()),
            everything: true,
            ..EventChanges::default()
        }),
    );
    w.sync.run().await;
    w.first.answer(
        "work",
        Ok(EventChanges {
            events: vec![event("c", "Planning", at("2026-12-11T09:00:00Z"))],
            removed: vec!["b".into()],
            point: Some("p2".into()),
            everything: false,
        }),
    );
    w.sync.run().await;
    assert_eq!(titles(&w.store, false), ["Standup", "Planning"]);

    w.first.answer("work", Err(ExtensionError::expired_point()));
    w.sync.run().await;

    let asked = w.first.asked.lock().unwrap().clone();
    let points: Vec<Option<&str>> = asked.iter().map(|(_, point)| point.as_deref()).collect();
    assert_eq!(points, [None, Some("p1"), Some("p2"), None]);
    assert!(titles(&w.store, false).is_empty());
}

#[tokio::test]
async fn only_the_window_from_a_year_back_to_a_year_ahead_is_kept() {
    let w = world();
    w.first.calendar("work");
    w.first.answer(
        "work",
        everything(vec![
            event("old", "Too old", at("2025-11-01T09:00:00Z")),
            event("now", "Soon", at("2026-12-08T09:00:00Z")),
            event("far", "Too far", at("2028-01-01T09:00:00Z")),
        ]),
    );

    w.sync.run().await;

    let all = w.store.events_between(DateTime::<Utc>::MIN_UTC, DateTime::<Utc>::MAX_UTC, false).unwrap();
    assert_eq!(all.into_iter().map(|e| e.title).collect::<Vec<_>>(), ["Soon"]);
}

#[tokio::test]
async fn the_assistant_reads_only_the_calendars_whose_switch_is_on() {
    let w = world();
    w.first.calendar("work");
    w.first.calendar("family");
    w.first.answer("work", everything(vec![event("a", "Standup", at("2026-12-08T09:00:00Z"))]));
    w.first.answer("family", everything(vec![event("b", "Dinner", at("2026-12-08T18:00:00Z"))]));
    w.sync.run().await;
    let family = w.store.calendars().unwrap().into_iter().find(|c| c.name == "FAMILY").unwrap();
    w.store.edit_calendar(&family.id, &family.name, family.colour.as_deref(), false).unwrap();

    assert_eq!(titles(&w.store, false), ["Standup", "Dinner"]);
    assert_eq!(titles(&w.store, true), ["Standup"]);
    let model = StoredCalendars::new(Arc::new(w.store.clone()), true);
    assert!(model.enabled());
    let read = model.between(at(NOW), at(NOW), at(NOW) + Duration::days(2)).await.unwrap();
    assert_eq!(read.into_iter().map(|e| e.title).collect::<Vec<_>>(), ["Standup"]);
}

#[tokio::test]
async fn with_no_linked_calendar_the_calendar_is_on_only_while_the_assistant_reads_an_event() {
    let store = SqliteStore::open_in_memory().unwrap();
    let calendar = StoredCalendars::new(Arc::new(store.clone()), true);
    assert!(!calendar.enabled());

    let personal = store.calendars().unwrap().remove(0);
    let fields = EventFields {
        title: "Dentist".into(),
        start: at(NOW),
        end: at(NOW) + Duration::hours(1),
        all_day: false,
        location: None,
        notes: String::new(),
    };
    store.put_local_event(None, &personal.id, &fields).unwrap();
    assert!(calendar.enabled());

    store.edit_calendar(&personal.id, &personal.name, None, false).unwrap();
    assert!(!calendar.enabled());
}
