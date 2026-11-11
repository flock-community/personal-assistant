use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use chrono_tz::Tz;
use pa_adapters::outbound::calendar::{Fetch, HttpGet, IcsCalendar, occurrences, parse_ics};
use pa_application::port::outbound::Calendar;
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

#[tokio::test]
async fn a_calendar_with_an_empty_address_is_off_and_fetches_nothing() {
    let fetch = Scripted::new(FIXTURE);
    let calendar = IcsCalendar::new("", zone(), fetch.clone()).unwrap();

    assert!(!calendar.enabled());
    assert!(calendar.upcoming(now(), 7).await.is_none());
    assert_eq!(fetch.fetches(), 0);
}

#[test]
fn an_address_that_is_not_https_stops_the_backend_and_the_message_does_not_name_it() {
    let refused =
        IcsCalendar::new("http://calendar.example.com/secret-token/basic.ics", zone(), Scripted::new(""));
    let message = refused.err().expect("refused").to_string();
    assert!(!message.contains("secret-token"));
}

#[tokio::test]
async fn a_read_is_kept_for_five_minutes() {
    let fetch = Scripted::new(FIXTURE);
    let calendar = IcsCalendar::new(ADDRESS, zone(), fetch.clone()).unwrap();

    calendar.upcoming(now(), 1).await;
    calendar.upcoming(now() + Duration::minutes(4), 1).await;
    assert_eq!(fetch.fetches(), 1);
    calendar.upcoming(now() + Duration::minutes(5), 1).await;
    assert_eq!(fetch.fetches(), 2);
}

#[tokio::test]
async fn a_failed_read_keeps_the_last_events_and_is_not_tried_again_until_five_minutes_have_passed() {
    let fetch = Scripted::new(FIXTURE);
    let calendar = IcsCalendar::new(ADDRESS, zone(), fetch.clone()).unwrap();
    let first = calendar.upcoming(now(), 7).await.unwrap();

    fetch.reachable.store(false, Ordering::SeqCst);
    let later = now() + Duration::minutes(6);
    let expected = occurrences(&parse_ics(FIXTURE).unwrap(), later, later + Duration::days(7), zone());
    assert_eq!(calendar.upcoming(later, 7).await.unwrap(), expected);
    calendar.upcoming(later + Duration::minutes(1), 7).await;
    assert_eq!(fetch.fetches(), 2);
    assert_eq!(first.len(), 6);
}

#[tokio::test]
async fn a_read_logs_the_number_of_events_and_its_time_and_neither_names_the_address_nor_an_event() {
    let fetch = Scripted::new(FIXTURE);
    let calendar = IcsCalendar::new(ADDRESS, zone(), fetch.clone()).unwrap();
    let (logs, _guard) = Logs::capture();

    calendar.upcoming(now(), 7).await;
    fetch.reachable.store(false, Ordering::SeqCst);
    calendar.upcoming(now() + Duration::minutes(5), 7).await;

    let lines = logs.lines();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("calendar read events=10 took_ms="), "{}", lines[0]);
    assert!(lines[1].starts_with("calendar read failed took_ms="), "{}", lines[1]);
    assert!(lines[1].ends_with(" cause=unreachable kept=true"), "{}", lines[1]);
    assert!(lines.iter().all(|line| !line.contains("secret-token") && !line.contains("Standup")));
}

#[tokio::test]
async fn before_any_read_works_the_calendar_has_no_events_to_give_and_text_that_is_not_ics_is_a_failed_read()
{
    let fetch = Scripted::new(FIXTURE);
    fetch.reachable.store(false, Ordering::SeqCst);
    let calendar = IcsCalendar::new(ADDRESS, zone(), fetch).unwrap();
    assert!(calendar.enabled());
    assert!(calendar.upcoming(now(), 7).await.is_none());

    let html = IcsCalendar::new(ADDRESS, zone(), Scripted::new("<html>not a calendar</html>")).unwrap();
    assert!(html.upcoming(now(), 7).await.is_none());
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
