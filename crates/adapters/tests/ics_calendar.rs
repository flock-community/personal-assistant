use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use chrono_tz::Tz;
use pa_adapters::outbound::calendar::{
    CALENDARS_KEY, Fetch, HttpGet, IcsEntry, IcsExtension, adopt_address, entries, occurrences, parse_ics,
    save_entries,
};
use pa_application::port::outbound::{
    CalendarExtension, EventFields, EventWindow, ExtensionStorage, ExtensionStore,
};
use pa_application::testing::{InMemoryStore, Logs};
use pa_domain::calendar::CalendarEvent;
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

const FIXTURE: &str = include_str!("fixtures/fixture.ics");
const OUTLOOK: &str = include_str!("fixtures/outlook.ics");
const ADDRESS: &str = "https://calendar.example.com/calendar/ical/secret-token/basic.ics";

fn zone() -> Tz {
    "Europe/Amsterdam".parse().unwrap()
}

fn now() -> DateTime<Utc> {
    "2026-10-26T06:00:00Z".parse().unwrap()
}

fn event(title: &str, start: &str, minutes: i64, location: Option<&str>, all_day: bool) -> CalendarEvent {
    let start: DateTime<Utc> = start.parse().unwrap();
    CalendarEvent {
        title: title.into(),
        start,
        end: start + Duration::minutes(minutes),
        all_day,
        location: location.map(str::to_string),
    }
}

/// Answers with the fixture while reachable, and counts the reads.
struct Scripted {
    text: String,
    reachable: AtomicBool,
    fetches: AtomicUsize,
}

impl Scripted {
    fn new(text: &str) -> Arc<Self> {
        Arc::new(Self { text: text.into(), reachable: AtomicBool::new(true), fetches: AtomicUsize::new(0) })
    }

    fn fetches(&self) -> usize {
        self.fetches.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl Fetch for Scripted {
    async fn get(&self, _: &str) -> Result<String, String> {
        self.fetches.fetch_add(1, Ordering::SeqCst);
        if self.reachable.load(Ordering::SeqCst) { Ok(self.text.clone()) } else { Err("unreachable".into()) }
    }
}

#[test]
fn the_events_of_the_window_soonest_first_with_recurrences_expanded_an_exdate_and_a_moved_occurrence_applied()
{
    let found = occurrences(&parse_ics(FIXTURE).unwrap(), now(), now() + Duration::days(10), zone());

    assert_eq!(
        found,
        [
            event("Early call", "2026-10-26T05:30:00Z", 60, None, false),
            event("Standup", "2026-10-26T08:30:00Z", 15, Some("Zoom"), false),
            event("Day off", "2026-10-26T23:00:00Z", 1440, None, true),
            event(
                "Lunch with Anouk about the move to Lisbon and what it means for the kids",
                "2026-10-28T11:30:00Z",
                60,
                Some("Café Lauw, Utrecht"),
                false
            ),
            event("Dentist", "2026-10-29T12:00:00Z", 60, None, false),
            event("Yoga", "2026-10-30T07:00:00Z", 60, None, false),
            event("Standup (moved)", "2026-11-02T10:00:00Z", 15, Some("Zoom"), false),
            event("Standup", "2026-11-04T08:30:00Z", 15, Some("Zoom"), false),
        ]
    );
}

#[test]
fn an_ics_text_with_crlf_line_ends_parses_the_same() {
    let crlf = FIXTURE.replace('\n', "\r\n");
    let titles: Vec<String> =
        occurrences(&parse_ics(&crlf).unwrap(), now(), now() + Duration::days(1), zone())
            .into_iter()
            .map(|e| e.title)
            .collect();
    assert_eq!(titles, ["Early call", "Standup", "Day off"]);
}

fn outlook(title: &str) -> Vec<String> {
    let from = "2026-10-20T00:00:00Z".parse().unwrap();
    let until = "2026-11-03T00:00:00Z".parse().unwrap();
    occurrences(&parse_ics(OUTLOOK).unwrap(), from, until, zone())
        .into_iter()
        .filter(|e| e.title == title)
        .map(|e| e.start.to_rfc3339())
        .collect()
}

#[test]
fn a_windows_zone_name_with_its_vtimezone_recurs_across_the_change_to_winter_time() {
    assert_eq!(outlook("Planning"), ["2026-10-23T08:00:00+00:00", "2026-10-30T09:00:00+00:00"]);
}

#[test]
fn a_windows_zone_name_without_a_vtimezone_resolves_to_its_iana_zone() {
    assert_eq!(outlook("Call with Seattle"), ["2026-10-28T15:00:00+00:00"]);
}

#[test]
fn a_zone_only_the_calendar_defines_follows_its_vtimezone_rules_and_a_utc_until_ends_the_recurrence() {
    assert_eq!(
        outlook("Review"),
        ["2026-10-31T08:00:00+00:00", "2026-11-01T09:00:00+00:00", "2026-11-02T09:00:00+00:00"]
    );
}

#[test]
fn a_quoted_zone_name_with_a_fixed_offset_vtimezone_resolves() {
    assert_eq!(outlook("Call with Mumbai"), ["2026-10-29T09:00:00+00:00"]);
}

#[test]
fn a_zone_name_nothing_defines_is_a_floating_time_in_the_configured_zone() {
    assert_eq!(outlook("Lunch"), ["2026-10-27T11:00:00+00:00"]);
}

fn storage() -> ExtensionStorage {
    ExtensionStorage::new(Arc::new(InMemoryStore::default()) as Arc<dyn ExtensionStore>, "ics")
}

fn window() -> EventWindow {
    EventWindow { from: now(), until: now() + Duration::days(7) }
}

fn extension_with(text: &str) -> (IcsExtension, Arc<Scripted>) {
    let storage = storage();
    save_entries(
        &storage,
        &[
            IcsEntry { id: "work".into(), name: "Work".into(), address: ADDRESS.into() },
            IcsEntry { id: "home".into(), name: "Home".into(), address: format!("{ADDRESS}?home") },
        ],
    )
    .unwrap();
    let fetch = Scripted::new(text);
    (IcsExtension::new(storage, zone(), fetch.clone()), fetch)
}

#[tokio::test]
async fn with_no_calendar_stored_the_extension_lists_none_and_fetches_nothing() {
    let fetch = Scripted::new(FIXTURE);
    let extension = IcsExtension::new(storage(), zone(), fetch.clone());

    assert!(extension.calendars().await.unwrap().is_empty());
    assert!(extension.changes("calendar", None, window()).await.is_err());
    assert_eq!(fetch.fetches(), 0);
}

#[tokio::test]
async fn each_address_is_one_read_only_calendar_under_the_name_the_user_gave_it() {
    let (extension, _) = extension_with(FIXTURE);

    let calendars = extension.calendars().await.unwrap();
    let named: Vec<(&str, &str, bool)> =
        calendars.iter().map(|c| (c.id.as_str(), c.name.as_str(), c.writable)).collect();
    assert_eq!(named, [("work", "Work", false), ("home", "Home", false)]);
}

#[tokio::test]
async fn a_read_gives_every_occurrence_in_the_window_each_with_its_own_id() {
    let (extension, fetch) = extension_with(FIXTURE);

    let changes = extension.changes("work", None, window()).await.unwrap();

    assert!(changes.everything);
    assert_eq!(changes.point, None);
    let mut read: Vec<CalendarEvent> = changes
        .events
        .iter()
        .map(|e| CalendarEvent {
            title: e.title.clone(),
            start: e.start,
            end: e.end,
            all_day: e.all_day,
            location: e.location.clone(),
        })
        .collect();
    read.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| a.title.cmp(&b.title)));
    let expected = occurrences(&parse_ics(FIXTURE).unwrap(), now(), now() + Duration::days(7), zone());
    assert_eq!(read, expected);
    let mut ids: Vec<&str> = changes.events.iter().map(|e| e.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), changes.events.len());
    assert!(changes.events.iter().any(|e| e.series.is_some() && e.original_start.is_some()));
    assert_eq!(fetch.fetches(), 1);
}

#[tokio::test]
async fn a_failed_read_is_an_error_and_neither_it_nor_the_log_names_the_address_or_an_event() {
    let (extension, fetch) = extension_with(FIXTURE);
    fetch.reachable.store(false, Ordering::SeqCst);
    let (logs, _guard) = Logs::capture();

    let error = extension.changes("work", None, window()).await.unwrap_err();

    assert_eq!(error.0, "unreachable");
    let lines = logs.lines();
    assert!(lines.iter().any(|line| line.starts_with("calendar read failed took_ms=")), "{lines:?}");
    assert!(lines.iter().all(|line| !line.contains("secret-token") && !line.contains("Standup")));
}

#[tokio::test]
async fn text_that_is_not_ics_is_a_failed_read() {
    let (extension, _) = extension_with("<html>not a calendar</html>");
    assert!(extension.changes("work", None, window()).await.is_err());
}

#[tokio::test]
async fn an_address_that_is_not_https_is_not_read_and_the_error_does_not_name_it() {
    let storage = storage();
    let address = "http://calendar.example.com/secret-token/basic.ics";
    save_entries(&storage, &[IcsEntry { id: "a".into(), name: "A".into(), address: address.into() }])
        .unwrap();
    let fetch = Scripted::new(FIXTURE);
    let extension = IcsExtension::new(storage, zone(), fetch.clone());

    let error = extension.changes("a", None, window()).await.unwrap_err();
    assert!(!error.0.contains("secret-token"));
    assert_eq!(fetch.fetches(), 0);
}

#[tokio::test]
async fn an_address_cannot_be_written() {
    let (extension, _) = extension_with(FIXTURE);
    let fields = EventFields {
        title: "x".into(),
        start: now(),
        end: now(),
        all_day: false,
        location: None,
        notes: String::new(),
    };
    assert!(extension.create("work", &fields, "k").await.is_err());
    assert!(extension.change("work", "id", &fields, None, "k").await.is_err());
    assert!(extension.delete("work", "id", None, "k").await.is_err());
}

#[test]
fn the_address_from_the_environment_becomes_the_calendar_named_calendar_once() {
    let storage = storage();
    adopt_address(&storage, ADDRESS).unwrap();
    let adopted = entries(&storage).unwrap();
    assert_eq!(adopted.len(), 1);
    assert_eq!((adopted[0].name.as_str(), adopted[0].address.as_str()), ("Calendar", ADDRESS));

    // The user removed it: the variable that is still set does not bring it back.
    save_entries(&storage, &[]).unwrap();
    adopt_address(&storage, ADDRESS).unwrap();
    assert!(entries(&storage).unwrap().is_empty());
}

#[test]
fn no_address_or_one_that_is_not_https_adopts_nothing() {
    let storage = storage();
    adopt_address(&storage, "").unwrap();
    adopt_address(&storage, "http://calendar.example.com/secret-token/basic.ics").unwrap();
    assert!(storage.get(CALENDARS_KEY).unwrap().is_none());
}

#[tokio::test]
async fn the_get_returns_the_body_of_a_200_answer_and_does_not_follow_a_redirect() {
    let server = MockServer::start().await;
    Mock::given(path("/basic.ics"))
        .respond_with(ResponseTemplate::new(200).set_body_string(FIXTURE))
        .mount(&server)
        .await;
    Mock::given(path("/moved.ics"))
        .respond_with(
            ResponseTemplate::new(302).insert_header("Location", format!("{}/basic.ics", server.uri())),
        )
        .mount(&server)
        .await;
    let address = format!("{}/basic.ics", server.uri());
    let get = HttpGet::new(&address, Arc::new(InMemoryStore::default())).unwrap();

    assert_eq!(get.get(&address).await.unwrap(), FIXTURE);
    assert_eq!(get.get(&format!("{}/moved.ics", server.uri())).await.unwrap_err(), "status 302");
}

#[tokio::test]
async fn the_get_reaches_only_the_origin_of_the_configured_address_and_records_any_other_as_a_blocked_call() {
    let configured = MockServer::start().await;
    let elsewhere = MockServer::start().await;
    Mock::given(path("/basic.ics"))
        .respond_with(ResponseTemplate::new(200).set_body_string(FIXTURE))
        .mount(&elsewhere)
        .await;
    let blocked = Arc::new(InMemoryStore::default());
    let get = HttpGet::new(&format!("{}/basic.ics", configured.uri()), blocked.clone()).unwrap();

    assert_eq!(get.get(&format!("{}/basic.ics", elsewhere.uri())).await.unwrap_err(), "blocked");
    assert!(elsewhere.received_requests().await.unwrap().is_empty());
    assert_eq!(blocked.blocked_calls()[0].target, elsewhere.uri());
}
