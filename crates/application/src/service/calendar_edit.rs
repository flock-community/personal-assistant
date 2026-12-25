//! The Calendar tab's changes to the Calendars and their Local Events (ADR 0077).

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;

use super::calendar::midnight;
use crate::port::inbound::{CalendarRefusal, Calendars, EventInput, HarnessSettings};
use crate::port::outbound::{CalendarStore, Clock, EventFields, ListedEvent, StoreError, StoredCalendar};

pub struct CalendarEditor {
    store: Arc<dyn CalendarStore>,
    harness: Arc<dyn HarnessSettings>,
    clock: Arc<dyn Clock>,
}

impl CalendarEditor {
    pub fn new(
        store: Arc<dyn CalendarStore>,
        harness: Arc<dyn HarnessSettings>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self { store, harness, clock }
    }

    fn calendar(&self, id: &str) -> Result<StoredCalendar, CalendarRefusal> {
        self.store.calendars()?.into_iter().find(|c| c.id == id).ok_or(CalendarRefusal::NotFound)
    }

    /// A Calendar the tab may write an Event in: a writable Local Calendar.
    // shortcut: a writable Linked Calendar is refused too until the Sync sends changes (PER-205).
    fn writable(&self, id: &str) -> Result<StoredCalendar, CalendarRefusal> {
        let calendar = self.calendar(id)?;
        if calendar.link.is_some() || !calendar.writable {
            return Err(CalendarRefusal::ReadOnly);
        }
        Ok(calendar)
    }

    fn local_event(&self, id: &str) -> Result<ListedEvent, CalendarRefusal> {
        let event = self.store.event(id)?.ok_or(CalendarRefusal::NotFound)?;
        self.writable(&event.calendar_id)?;
        Ok(event)
    }
}

/// `#rrggbb`, or nothing.
fn colour(colour: Option<&str>) -> Result<Option<&str>, CalendarRefusal> {
    match colour.map(str::trim).filter(|c| !c.is_empty()) {
        None => Ok(None),
        Some(c) if c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|d| d.is_ascii_hexdigit()) => {
            Ok(Some(c))
        }
        Some(_) => Err(CalendarRefusal::Invalid("colour".into())),
    }
}

fn name(name: &str) -> Result<&str, CalendarRefusal> {
    Some(name.trim()).filter(|n| !n.is_empty()).ok_or_else(|| CalendarRefusal::Invalid("name".into()))
}

/// A wall time of the client in `zone`: a date is its midnight.
fn wall(zone: Tz, text: &str, all_day: bool) -> Option<DateTime<Utc>> {
    if all_day {
        return NaiveDate::parse_from_str(text, "%Y-%m-%d").ok().map(|day| midnight(zone, day));
    }
    let at = NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M").ok()?;
    zone.from_local_datetime(&at).earliest().map(|at| at.with_timezone(&Utc))
}

fn fields(zone: Tz, input: &EventInput) -> Result<EventFields, CalendarRefusal> {
    let invalid = |what: &str| CalendarRefusal::Invalid(what.into());
    let title = input.title.trim();
    if title.is_empty() {
        return Err(invalid("title"));
    }
    let start = wall(zone, &input.start, input.all_day).ok_or_else(|| invalid("start"))?;
    let end = wall(zone, &input.end, input.all_day).ok_or_else(|| invalid("end"))?;
    if end < start {
        return Err(invalid("end"));
    }
    Ok(EventFields {
        title: title.into(),
        start,
        end,
        all_day: input.all_day,
        location: input.location.as_deref().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string),
        notes: input.notes.trim().into(),
    })
}

#[async_trait]
impl Calendars for CalendarEditor {
    async fn zone(&self) -> Tz {
        self.harness.view().await.saved.settings.place.zone
    }

    fn calendars(&self) -> Result<Vec<StoredCalendar>, StoreError> {
        self.store.calendars()
    }

    fn create_calendar(&self, given: &str, hue: Option<&str>) -> Result<StoredCalendar, CalendarRefusal> {
        Ok(self.store.create_calendar(name(given)?, colour(hue)?)?)
    }

    fn edit_calendar(
        &self,
        id: &str,
        given: &str,
        hue: Option<&str>,
        assistant_reads: Option<bool>,
    ) -> Result<StoredCalendar, CalendarRefusal> {
        let calendar = self.calendar(id)?;
        let given = name(given)?;
        if calendar.link.is_some() && given != calendar.name {
            return Err(CalendarRefusal::LinkedCalendar);
        }
        let reads = assistant_reads.unwrap_or(calendar.assistant_reads);
        self.store.edit_calendar(id, given, colour(hue)?, reads)?.ok_or(CalendarRefusal::NotFound)
    }

    fn delete_calendar(&self, id: &str) -> Result<StoredCalendar, CalendarRefusal> {
        let calendars = self.store.calendars()?;
        let calendar = calendars.iter().find(|c| c.id == id).ok_or(CalendarRefusal::NotFound)?;
        if calendar.link.is_some() {
            return Err(CalendarRefusal::LinkedCalendar);
        }
        if calendars.iter().filter(|c| c.link.is_none()).count() == 1 {
            return Err(CalendarRefusal::LastCalendar);
        }
        self.store.delete_calendar(id)?;
        Ok(calendar.clone())
    }

    async fn events(&self, days: Option<(NaiveDate, NaiveDate)>) -> Result<Vec<ListedEvent>, StoreError> {
        let (from, until) = match days {
            Some((from, until)) => {
                let zone = self.zone().await;
                (midnight(zone, from), midnight(zone, until))
            }
            None => {
                let now = self.clock.now();
                let days = self.harness.view().await.saved.settings.calendar_days;
                (now, now + Duration::days(i64::from(days)))
            }
        };
        self.store.listed_between(from, until)
    }

    async fn create_event(&self, input: &EventInput) -> Result<ListedEvent, CalendarRefusal> {
        self.writable(&input.calendar_id)?;
        let fields = fields(self.zone().await, input)?;
        Ok(self.store.put_local_event(None, &input.calendar_id, &fields)?)
    }

    async fn edit_event(&self, id: &str, input: &EventInput) -> Result<ListedEvent, CalendarRefusal> {
        self.local_event(id)?;
        self.writable(&input.calendar_id)?;
        let fields = fields(self.zone().await, input)?;
        Ok(self.store.put_local_event(Some(id), &input.calendar_id, &fields)?)
    }

    fn delete_event(&self, id: &str) -> Result<ListedEvent, CalendarRefusal> {
        let event = self.local_event(id)?;
        self.store.delete_event(id)?;
        Ok(event)
    }
}
