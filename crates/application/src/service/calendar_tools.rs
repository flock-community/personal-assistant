//! The tools the model reads the Calendars with (ADR 0077).

use std::sync::Arc;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use chrono_tz::Tz;
use pa_domain::calendar::{MAX_LOCATION, MAX_TITLE, one_line};
use pa_domain::connector::{ModelTool, ToolCall, ToolExchange, wrap_connector_content};
use serde_json::{Value, json};

use super::calendar::midnight;
use super::tasks::{text_property, tool};
use crate::port::outbound::{CalendarStore, ListedEvent, StoreError, StoredCalendar};
use crate::settings::LiveSettings;

pub const CALENDAR_EVENTS_TOOL: &str = "calendar_events";
/// The note at the cut of a listing that is longer than the limit for a tool result.
pub const EVENTS_CUT_NOTE: &str = "[Cut here: there are more events than fit. Ask for fewer days.]";

const DAYS_FORM: &str = "Not read: give from and to as days, YYYY-MM-DD.";

/// The Calendars as the model reads them: only the ones whose switch "the assistant reads it" is on. Not a Connector:
/// nothing leaves the machine. An answer that holds text of a Linked Calendar is Connector content (ADR 0077).
pub struct CalendarTools {
    store: Arc<dyn CalendarStore>,
    settings: LiveSettings,
}

impl CalendarTools {
    pub fn new(store: Arc<dyn CalendarStore>, settings: LiveSettings) -> Self {
        Self { store, settings }
    }

    pub fn tools() -> Vec<ModelTool> {
        let day =
            |which: &str| text_property(&format!("The {which} day as YYYY-MM-DD, in the user's time zone"));
        vec![tool(
            CALENDAR_EVENTS_TOOL,
            "List the events in the user's calendars from one day to another, both included, soonest first. Each line starts with the event's id. For one day, give the same day as from and to. Call this for any question about the user's agenda, plans or free time on given days.",
            json!({
                "from": day("first"),
                "to": day("last"),
                "calendars": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "The names of the calendars to read; leave out to read all of them"
                }
            }),
            &["from", "to"],
        )]
    }

    pub fn offers(tool: &str) -> bool {
        tool == CALENDAR_EVENTS_TOOL
    }

    /// Whether the calendar feature is on (ADR 0069). While it is off the tools are not offered and not answered.
    pub fn enabled(&self) -> bool {
        self.settings.get().calendar_enabled
    }

    /// Answers the model's call.
    pub fn answer(&self, call: ToolCall) -> Result<ToolExchange, StoreError> {
        let arguments = serde_json::from_str::<Value>(&call.arguments).unwrap_or_default();
        let day = |key: &str| {
            arguments
                .get(key)
                .and_then(Value::as_str)
                .and_then(|d| NaiveDate::parse_from_str(d.trim(), "%Y-%m-%d").ok())
        };
        let (Some(from), Some(to)) = (day("from"), day("to")) else {
            return Ok(ToolExchange::told(call, DAYS_FORM));
        };
        if to < from {
            return Ok(ToolExchange::told(call, "Not read: to is before from."));
        }
        let readable: Vec<StoredCalendar> =
            self.store.calendars()?.into_iter().filter(|c| c.assistant_reads).collect();
        let chosen = match chosen(&readable, &arguments) {
            Ok(chosen) => chosen,
            Err(unknown) => {
                let names: Vec<&str> = readable.iter().map(|c| c.name.as_str()).collect();
                let told = format!(
                    "Not read: there is no calendar named '{}'. The calendars are: {}.",
                    one_line(&unknown, MAX_TITLE),
                    names.join(", ")
                );
                return Ok(told_from(call, told, readable.iter().collect::<Vec<_>>().as_slice()));
            }
        };
        let zone = self.settings.get().place.zone;
        let until = to.succ_opt().unwrap_or(to);
        let events: Vec<ListedEvent> = self
            .store
            .listed_between(midnight(zone, from), midnight(zone, until))?
            .into_iter()
            .filter(|e| chosen.iter().any(|c| c.id == e.calendar_id))
            .collect();
        if events.is_empty() {
            return Ok(ToolExchange::told(call, format!("No events from {from} to {to}.")));
        }
        let of = |event: &ListedEvent| chosen.iter().copied().find(|c| c.id == event.calendar_id);
        let mut lines = vec![format!("Events from {from} to {to}, times in {}:", zone.name())];
        lines.extend(events.iter().map(|e| line(e, of(e).map_or("", |c| c.name.as_str()), zone)));
        let shown: Vec<&StoredCalendar> = events.iter().filter_map(of).collect();
        Ok(told_from(call, lines.join("\n"), &shown))
    }
}

/// The readable Calendars the call names, or all of them when it names none. Err is a name that none of them has.
fn chosen<'a>(readable: &'a [StoredCalendar], arguments: &Value) -> Result<Vec<&'a StoredCalendar>, String> {
    let named: Vec<&str> = match arguments.get("calendars") {
        Some(Value::Array(names)) => names.iter().filter_map(Value::as_str).collect(),
        Some(Value::String(name)) => vec![name],
        _ => Vec::new(),
    };
    let named: Vec<&str> = named.into_iter().map(str::trim).filter(|n| !n.is_empty()).collect();
    if named.is_empty() {
        return Ok(readable.iter().collect());
    }
    let mut chosen = Vec::new();
    for name in named {
        let found: Vec<&StoredCalendar> =
            readable.iter().filter(|c| c.name.to_lowercase() == name.to_lowercase()).collect();
        if found.is_empty() {
            return Err(name.to_string());
        }
        chosen.extend(found);
    }
    Ok(chosen)
}

/// What the model is told, as Connector content when one of `calendars`, whose text it holds, is a Linked Calendar.
fn told_from(call: ToolCall, told: String, calendars: &[&StoredCalendar]) -> ToolExchange {
    match calendars.iter().find_map(|c| c.link.as_ref()) {
        Some((extension, _)) => ToolExchange {
            result: wrap_connector_content(extension, &call.name, &told),
            call,
            connector_content: true,
            links: Vec::new(),
        },
        None => ToolExchange::told(call, told),
    }
}

/// One Event as a listing writes it: its id, when it is, its title, its place and its Calendar.
fn line(listed: &ListedEvent, calendar: &str, zone: Tz) -> String {
    let event = &listed.event;
    let local = |at: DateTime<Utc>| at.with_timezone(&zone);
    let day = |at: DateTime<Utc>| local(at).format("%Y-%m-%d %a").to_string();
    let time = |at: DateTime<Utc>| local(at).format("%H:%M").to_string();
    let when = if event.all_day {
        // The end of a whole-day Event is the midnight after its last day.
        let last = event.end - Duration::seconds(1);
        if event.end > event.start && day(last) != day(event.start) {
            format!("{} to {} all day", day(event.start), day(last))
        } else {
            format!("{} all day", day(event.start))
        }
    } else if event.end == event.start {
        format!("{} {}", day(event.start), time(event.start))
    } else if event.end - event.start < Duration::hours(24) {
        format!("{} {}-{}", day(event.start), time(event.start), time(event.end))
    } else {
        format!("{} {} to {} {}", day(event.start), time(event.start), day(event.end), time(event.end))
    };
    let title =
        Some(one_line(&event.title, MAX_TITLE)).filter(|t| !t.is_empty()).unwrap_or("(no title)".into());
    let mut parts = vec![listed.id.clone(), when, title];
    parts.extend(event.location.as_deref().map(|l| one_line(l, MAX_LOCATION)).filter(|l| !l.is_empty()));
    parts.push(format!("[{}]", one_line(calendar, MAX_LOCATION)));
    parts.join(" · ")
}
