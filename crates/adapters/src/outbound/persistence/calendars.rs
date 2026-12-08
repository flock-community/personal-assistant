use chrono::{DateTime, Utc};
use pa_application::port::outbound::{
    CalendarStore, EventChanges, EventFields, EventWindow, ListedEvent, RemoteCalendar, StoreError,
    StoredCalendar,
};
use pa_domain::calendar::CalendarEvent;
use rusqlite::{Connection, OptionalExtension, Row, params};
use uuid::Uuid;

use super::SqliteStore;

const CALENDAR_COLUMNS: &str = "id, name, colour, assistant_reads, extension, external_id, writable";

fn to_calendar(row: &Row<'_>) -> rusqlite::Result<StoredCalendar> {
    let extension: Option<String> = row.get(4)?;
    let external_id: Option<String> = row.get(5)?;
    Ok(StoredCalendar {
        id: row.get(0)?,
        name: row.get(1)?,
        colour: row.get(2)?,
        assistant_reads: row.get(3)?,
        link: extension.zip(external_id),
        writable: row.get(6)?,
    })
}

fn instant(seconds: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(seconds, 0).unwrap_or_default()
}

const LISTED: &str =
    "SELECT e.id, e.calendar_id, e.title, e.start_at, e.end_at, e.all_day, e.location, e.notes,
        e.attendees, k.writable, k.extension IS NOT NULL
    FROM calendar_events e JOIN calendars k ON k.id = e.calendar_id";

fn to_listed(row: &Row<'_>) -> rusqlite::Result<ListedEvent> {
    let attendees: Vec<String> = serde_json::from_str(&row.get::<_, String>(8)?).unwrap_or_default();
    let writable: bool = row.get(9)?;
    let linked: bool = row.get(10)?;
    Ok(ListedEvent {
        id: row.get(0)?,
        calendar_id: row.get(1)?,
        event: CalendarEvent {
            title: row.get(2)?,
            start: instant(row.get(3)?),
            end: instant(row.get(4)?),
            all_day: row.get(5)?,
            location: row.get(6)?,
        },
        notes: row.get(7)?,
        // A change to an Event with attendees in a Linked Calendar is refused (ADR 0077).
        writable: writable && !(linked && !attendees.is_empty()),
        attendees,
    })
}

fn calendar_by_id(c: &Connection, id: &str) -> rusqlite::Result<Option<StoredCalendar>> {
    c.query_row(&format!("SELECT {CALENDAR_COLUMNS} FROM calendars WHERE id = ?1"), [id], to_calendar)
        .optional()
}

fn listed(c: &Connection, id: &str) -> rusqlite::Result<Option<ListedEvent>> {
    c.query_row(&format!("{LISTED} WHERE e.id = ?1"), [id], to_listed).optional()
}

fn linked(c: &Connection, extension: &str) -> rusqlite::Result<Vec<StoredCalendar>> {
    c.prepare(&format!("SELECT {CALENDAR_COLUMNS} FROM calendars WHERE extension = ?1 ORDER BY name, id"))?
        .query_map([extension], to_calendar)?
        .collect()
}

impl CalendarStore for SqliteStore {
    fn calendars(&self) -> Result<Vec<StoredCalendar>, StoreError> {
        self.with(|c| {
            // The Local Calendars first, then each Extension's, each by name.
            c.prepare(&format!(
                "SELECT {CALENDAR_COLUMNS} FROM calendars ORDER BY extension IS NOT NULL, extension, name, id"
            ))?
            .query_map([], to_calendar)?
            .collect()
        })
    }

    fn put_linked_calendars(
        &self,
        extension: &str,
        listed: &[RemoteCalendar],
    ) -> Result<Vec<StoredCalendar>, StoreError> {
        self.atomic(|c| {
            for calendar in listed {
                c.execute(
                    "INSERT INTO calendars (id, name, colour, extension, external_id, writable)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT (extension, external_id) WHERE extension IS NOT NULL
                     DO UPDATE SET name = excluded.name, colour = excluded.colour, writable = excluded.writable",
                    params![
                        Uuid::new_v4().to_string(),
                        calendar.name,
                        calendar.colour,
                        extension,
                        calendar.id,
                        calendar.writable
                    ],
                )?;
            }
            for stored in linked(c, extension)? {
                let (_, external_id) = stored.link.as_ref().expect("a linked calendar");
                if !listed.iter().any(|calendar| &calendar.id == external_id) {
                    // Its Events go with it (ON DELETE CASCADE).
                    c.execute("DELETE FROM calendars WHERE id = ?1", [&stored.id])?;
                }
            }
            linked(c, extension)
        })
    }

    fn apply_event_changes(
        &self,
        calendar: &str,
        window: EventWindow,
        changes: &EventChanges,
    ) -> Result<(), StoreError> {
        self.atomic(|c| {
            if changes.everything {
                let listed: Vec<&str> = changes.events.iter().map(|event| event.id.as_str()).collect();
                let held: Vec<String> = c
                    .prepare("SELECT external_id FROM calendar_events WHERE calendar_id = ?1 AND external_id IS NOT NULL")?
                    .query_map([calendar], |row| row.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                for gone in held.iter().filter(|id| !listed.contains(&id.as_str())) {
                    c.execute(
                        "DELETE FROM calendar_events WHERE calendar_id = ?1 AND external_id = ?2",
                        params![calendar, gone],
                    )?;
                }
            }
            for gone in &changes.removed {
                c.execute(
                    "DELETE FROM calendar_events WHERE calendar_id = ?1 AND external_id = ?2",
                    params![calendar, gone],
                )?;
            }
            for event in &changes.events {
                let attendees = serde_json::to_string(&event.attendees).unwrap_or_else(|_| "[]".into());
                c.execute(
                    "INSERT INTO calendar_events (id, calendar_id, external_id, title, start_at, end_at, all_day,
                         location, notes, series, original_start, version, attendees)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                     ON CONFLICT (calendar_id, external_id) WHERE external_id IS NOT NULL DO UPDATE SET
                         title = excluded.title, start_at = excluded.start_at, end_at = excluded.end_at,
                         all_day = excluded.all_day, location = excluded.location, notes = excluded.notes,
                         series = excluded.series, original_start = excluded.original_start,
                         version = excluded.version, attendees = excluded.attendees",
                    params![
                        Uuid::new_v4().to_string(),
                        calendar,
                        event.id,
                        event.title,
                        event.start.timestamp(),
                        event.end.timestamp(),
                        event.all_day,
                        event.location,
                        event.notes,
                        event.series,
                        event.original_start.map(|at| at.timestamp()),
                        event.version,
                        attendees
                    ],
                )?;
            }
            // Only the window is kept (ADR 0077).
            c.execute(
                "DELETE FROM calendar_events WHERE calendar_id = ?1 AND (end_at < ?2 OR start_at >= ?3)",
                params![calendar, window.from.timestamp(), window.until.timestamp()],
            )?;
            c.execute("UPDATE calendars SET point = ?2 WHERE id = ?1", params![calendar, changes.point])?;
            Ok(())
        })
    }

    fn event_point(&self, calendar: &str) -> Result<Option<String>, StoreError> {
        self.with(|c| {
            c.query_row("SELECT point FROM calendars WHERE id = ?1", [calendar], |row| row.get(0))
                .optional()
                .map(Option::flatten)
        })
    }

    fn set_assistant_reads(&self, calendar: &str, reads: bool) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute("UPDATE calendars SET assistant_reads = ?2 WHERE id = ?1", params![calendar, reads])
        })
        .map(drop)
    }

    fn create_calendar(&self, name: &str, colour: Option<&str>) -> Result<StoredCalendar, StoreError> {
        self.atomic(|c| {
            let id = Uuid::new_v4().to_string();
            c.execute(
                "INSERT INTO calendars (id, name, colour) VALUES (?1, ?2, ?3)",
                params![id, name, colour],
            )?;
            Ok(calendar_by_id(c, &id)?.expect("just inserted"))
        })
    }

    fn edit_calendar(
        &self,
        id: &str,
        name: &str,
        colour: Option<&str>,
        assistant_reads: bool,
    ) -> Result<Option<StoredCalendar>, StoreError> {
        self.atomic(|c| {
            c.execute(
                "UPDATE calendars SET name = ?2, colour = ?3, assistant_reads = ?4 WHERE id = ?1",
                params![id, name, colour, assistant_reads],
            )?;
            calendar_by_id(c, id)
        })
    }

    fn delete_calendar(&self, id: &str) -> Result<(), StoreError> {
        self.with(|c| c.execute("DELETE FROM calendars WHERE id = ?1", [id])).map(drop)
    }

    fn listed_between(
        &self,
        from: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<ListedEvent>, StoreError> {
        self.with(|c| {
            c.prepare(&format!(
                "{LISTED} WHERE e.start_at < ?2 AND (e.end_at > ?1 OR e.start_at >= ?1) ORDER BY e.start_at, e.title"
            ))?
            .query_map(params![from.timestamp(), until.timestamp()], to_listed)?
            .collect()
        })
    }

    fn event(&self, id: &str) -> Result<Option<ListedEvent>, StoreError> {
        self.with(|c| listed(c, id))
    }

    fn put_local_event(
        &self,
        id: Option<&str>,
        calendar: &str,
        fields: &EventFields,
    ) -> Result<ListedEvent, StoreError> {
        self.atomic(|c| {
            let id = id.map_or_else(|| Uuid::new_v4().to_string(), str::to_string);
            c.execute(
                "INSERT INTO calendar_events (id, calendar_id, title, start_at, end_at, all_day, location, notes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT (id) DO UPDATE SET calendar_id = excluded.calendar_id, title = excluded.title,
                     start_at = excluded.start_at, end_at = excluded.end_at, all_day = excluded.all_day,
                     location = excluded.location, notes = excluded.notes",
                params![
                    id,
                    calendar,
                    fields.title,
                    fields.start.timestamp(),
                    fields.end.timestamp(),
                    fields.all_day,
                    fields.location,
                    fields.notes
                ],
            )?;
            Ok(listed(c, &id)?.expect("just written"))
        })
    }

    fn delete_event(&self, id: &str) -> Result<(), StoreError> {
        self.with(|c| c.execute("DELETE FROM calendar_events WHERE id = ?1", [id])).map(drop)
    }

    fn events_between(
        &self,
        from: DateTime<Utc>,
        until: DateTime<Utc>,
        assistant_only: bool,
    ) -> Result<Vec<CalendarEvent>, StoreError> {
        self.with(|c| {
            // An event without length counts when it starts in the span.
            c.prepare(
                "SELECT e.title, e.start_at, e.end_at, e.all_day, e.location
                 FROM calendar_events e JOIN calendars k ON k.id = e.calendar_id
                 WHERE e.start_at < ?2 AND (e.end_at > ?1 OR e.start_at >= ?1) AND (?3 = 0 OR k.assistant_reads = 1)
                 ORDER BY e.start_at, e.title",
            )?
            .query_map(params![from.timestamp(), until.timestamp(), assistant_only], |row| {
                Ok(CalendarEvent {
                    title: row.get(0)?,
                    start: instant(row.get(1)?),
                    end: instant(row.get(2)?),
                    all_day: row.get(3)?,
                    location: row.get(4)?,
                })
            })?
            .collect()
        })
    }
}
