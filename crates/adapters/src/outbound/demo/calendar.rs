use async_trait::async_trait;
use chrono::{DateTime, Duration, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use pa_application::port::outbound::{
    CalendarExtension, EventChanges, EventFields, EventWindow, ExtensionError, RemoteCalendar, RemoteEvent,
};
use pa_domain::calendar::CalendarEvent;
use serde::Deserialize;

/// `calendar.json`: the events, each on a day relative to today.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CalendarFixture {
    events: Vec<EventEntry>,
}

/// One event. `day` is 0 for today, 1 for tomorrow, -1 for yesterday. An event with `start` (`HH:MM` in the place's
/// zone) lasts `minutes`; one without is all day and lasts `days`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EventEntry {
    day: i64,
    title: String,
    #[serde(default)]
    start: Option<String>,
    #[serde(default)]
    minutes: Option<i64>,
    #[serde(default)]
    days: Option<i64>,
    #[serde(default)]
    location: Option<String>,
}

#[derive(Debug)]
struct Event {
    day: i64,
    title: String,
    /// None for an all-day event.
    start: Option<NaiveTime>,
    length: Duration,
    location: Option<String>,
}

/// The calendar of `calendar.json` (ADR 0073). The events move with the clock: an event on day 1 is always tomorrow,
/// counted in the place's zone from the moment the calendar is asked.
pub struct DemoCalendar {
    zone: Tz,
    events: Vec<Event>,
}

impl DemoCalendar {
    pub(super) fn new(fixture: CalendarFixture, zone: Tz) -> Result<Self, String> {
        let events = fixture
            .events
            .into_iter()
            .map(|entry| {
                let start = match &entry.start {
                    Some(text) => Some(NaiveTime::parse_from_str(text, "%H:%M").map_err(|_| {
                        format!("calendar.json: the start {text} of {} is not HH:MM", entry.title)
                    })?),
                    None => None,
                };
                let length = match start {
                    Some(_) => Duration::minutes(entry.minutes.unwrap_or(60)),
                    None => Duration::days(entry.days.unwrap_or(1)),
                };
                Ok(Event { day: entry.day, title: entry.title, start, length, location: entry.location })
            })
            .collect::<Result<_, String>>()?;
        Ok(Self { zone, events })
    }

    fn at(&self, now: DateTime<Utc>) -> Vec<CalendarEvent> {
        let today = now.with_timezone(&self.zone).date_naive();
        let mut found: Vec<CalendarEvent> = self
            .events
            .iter()
            .filter_map(|event| {
                let day = today + Duration::days(event.day);
                let wall = day.and_time(event.start.unwrap_or(NaiveTime::MIN));
                let start = self.zone.from_local_datetime(&wall).earliest()?.with_timezone(&Utc);
                Some(CalendarEvent {
                    title: event.title.clone(),
                    start,
                    end: start + event.length,
                    all_day: event.start.is_none(),
                    location: event.location.clone(),
                })
            })
            .collect();
        found.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| a.title.cmp(&b.title)));
        found
    }
}

/// The one calendar of the demo, read only, as an ICS address is (ADR 0077).
#[async_trait]
impl CalendarExtension for DemoCalendar {
    async fn calendars(&self) -> Result<Vec<RemoteCalendar>, ExtensionError> {
        Ok(vec![RemoteCalendar { id: "demo".into(), name: "Calendar".into(), colour: None, writable: false }])
    }

    async fn changes(
        &self,
        _: &str,
        _: Option<&str>,
        window: EventWindow,
    ) -> Result<EventChanges, ExtensionError> {
        let events = self
            .at(Utc::now())
            .into_iter()
            .filter(|event| event.start < window.until && event.end > window.from)
            .enumerate()
            .map(|(index, event)| RemoteEvent {
                id: index.to_string(),
                title: event.title,
                start: event.start,
                end: event.end,
                all_day: event.all_day,
                location: event.location,
                notes: String::new(),
                series: None,
                original_start: None,
                version: None,
                attendees: Vec::new(),
            })
            .collect();
        Ok(EventChanges { events, removed: Vec::new(), point: None, everything: true })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_fall_on_days_counted_from_today_in_the_zone() {
        let fixture: CalendarFixture = serde_json::from_value(serde_json::json!({ "events": [
            { "day": 1, "start": "09:30", "minutes": 30, "title": "Standup", "location": "Online" },
            { "day": 0, "title": "Mum's birthday" },
            { "day": 9, "start": "10:00", "title": "Far away" }
        ]}))
        .unwrap();
        let calendar = DemoCalendar::new(fixture, chrono_tz::Europe::Amsterdam).unwrap();
        // 22:30 UTC on 3 December is 23:30 in Amsterdam: still the 3rd there.
        let now = Utc.with_ymd_and_hms(2026, 12, 3, 22, 30, 0).unwrap();
        let events: Vec<CalendarEvent> = calendar
            .at(now)
            .into_iter()
            .filter(|e| e.start < now + Duration::days(7) && e.end > now)
            .collect();
        let titles: Vec<&str> = events.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, ["Mum's birthday", "Standup"]);
        assert!(events[0].all_day);
        assert_eq!(events[1].start, Utc.with_ymd_and_hms(2026, 12, 4, 8, 30, 0).unwrap());
        assert_eq!(events[1].end - events[1].start, Duration::minutes(30));
        assert_eq!(events[1].location.as_deref(), Some("Online"));
    }

    #[test]
    fn a_start_that_is_not_a_time_stops_the_load() {
        let fixture: CalendarFixture = serde_json::from_value(
            serde_json::json!({ "events": [{ "day": 0, "start": "9h", "title": "x" }] }),
        )
        .unwrap();
        assert!(DemoCalendar::new(fixture, chrono_tz::Europe::Amsterdam).is_err());
    }
}
