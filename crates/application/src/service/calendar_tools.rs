//! The tools the model changes the user's Local Calendars with (ADR 0077, ADR 0095).

use std::sync::Arc;

use chrono::{DateTime, Days, Duration, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use chrono_tz::Tz;
use pa_domain::calendar::{MAX_TITLE, event_line};
use pa_domain::connector::{ModelTool, PendingApproval, ToolCall, ToolExchange};
use pa_domain::model::ApprovalId;
use pa_domain::vault::text as one_line;
use serde_json::{Value, json};

use super::local_writes;
use super::outbound::TurnInProgress;
use super::tasks::{text_property, tool};
use crate::port::inbound::{CalendarRefusal, Calendars, EventInput};
use crate::port::outbound::{ApprovalStore, Clock, ListedEvent, StoreError, StoredCalendar};
use crate::settings::LiveSettings;

pub const CREATE_EVENT_TOOL: &str = "create_event";
pub const CHANGE_EVENT_TOOL: &str = "change_event";
pub const DELETE_EVENT_TOOL: &str = "delete_event";
/// The name an Event write's Approval carries in the place of a Connector's.
pub const CALENDAR_APPROVAL: &str = "calendar";

/// How far ahead an Event is looked for when the model does not say when it is: as far as Linked Events are stored.
const LOOK_AHEAD: Days = Days::new(366);
const MAX_SHOWN: usize = 200;

/// The writes of the model to the Calendars it may read, through the same port as the Calendar tab. Not a Connector:
/// nothing leaves the machine. An Event is named by its title, in any case, and when it is.
pub struct CalendarTools {
    calendars: Arc<dyn Calendars>,
    approvals: Arc<dyn ApprovalStore>,
    clock: Arc<dyn Clock>,
    settings: LiveSettings,
}

/// A whole day or a time on one, on the user's clock.
#[derive(Clone, Copy, PartialEq)]
enum When {
    Day(NaiveDate),
    At(NaiveDateTime),
}

impl When {
    fn parse(text: &str) -> Option<Self> {
        if let Ok(day) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
            return Some(Self::Day(day));
        }
        let text = text.replacen(' ', "T", 1);
        ["%Y-%m-%dT%H:%M", "%Y-%m-%dT%H:%M:%S"]
            .iter()
            .find_map(|form| NaiveDateTime::parse_from_str(&text, form).ok())
            .map(Self::At)
    }

    fn day(self) -> NaiveDate {
        match self {
            Self::Day(day) => day,
            Self::At(at) => at.date(),
        }
    }

    fn is_day(self) -> bool {
        matches!(self, Self::Day(_))
    }
}

/// When an Event is: its start and its end, which is exclusive, on the user's clock.
#[derive(Clone, Copy)]
struct Span {
    start: NaiveDateTime,
    end: NaiveDateTime,
    all_day: bool,
}

impl Span {
    /// From `start` to `end`, whose day is included for whole days. Without an end it takes `length`, or else one day
    /// or one hour.
    fn new(start: When, end: Option<When>, length: Option<Duration>) -> Result<Self, String> {
        let all_day = start.is_day();
        let from = match start {
            When::Day(day) => day.and_time(NaiveTime::MIN),
            When::At(at) => at,
        };
        let until = match end {
            None => from.checked_add_signed(length.unwrap_or(if all_day {
                Duration::days(1)
            } else {
                Duration::hours(1)
            })),
            Some(end) if end.is_day() != all_day => {
                return Err("give start and end both as days, or both as times.".into());
            }
            Some(When::Day(last)) => last.and_time(NaiveTime::MIN).checked_add_days(Days::new(1)),
            Some(When::At(at)) => Some(at),
        };
        let until = until.ok_or("that day is out of range.")?;
        if until < from || (all_day && until == from) {
            return Err("the end is before the start.".into());
        }
        Ok(Self { start: from, end: until, all_day })
    }

    fn of(listed: &ListedEvent, zone: Tz) -> Self {
        let event = &listed.event;
        let local = |at: DateTime<Utc>| at.with_timezone(&zone).naive_local();
        if !event.all_day {
            return Self { start: local(event.start), end: local(event.end), all_day: false };
        }
        // By their dates: where summer time skips midnight, a day starts at one o'clock.
        let first = local(event.start).date();
        let last = local(event.end - Duration::seconds(1)).date().max(first);
        let midnight = |day: NaiveDate| day.and_time(NaiveTime::MIN);
        Self { start: midnight(first), end: midnight(last) + Duration::days(1), all_day: true }
    }

    fn starts(&self) -> When {
        if self.all_day { When::Day(self.start.date()) } else { When::At(self.start) }
    }

    fn written(&self, at: NaiveDateTime) -> String {
        at.format(if self.all_day { "%Y-%m-%d" } else { "%Y-%m-%dT%H:%M" }).to_string()
    }
}

/// The text the model gave for `key`, trimmed; None when it left it out.
fn given<'a>(arguments: &'a Value, key: &str) -> Option<&'a str> {
    arguments.get(key).and_then(Value::as_str).map(str::trim)
}

/// The day or time the model gave for `key`, or None when it gave none.
fn when(arguments: &Value, key: &str) -> Result<Option<When>, String> {
    match given(arguments, key).filter(|t| !t.is_empty()) {
        None => Ok(None),
        Some(text) => When::parse(text)
            .map(Some)
            .ok_or_else(|| format!("write {key} as YYYY-MM-DDTHH:MM, or as YYYY-MM-DD for a whole day.")),
    }
}

/// What an Event write does, in words, for its Approval. Display only: the arguments stay the authority.
fn described(call: &ToolCall) -> String {
    let arguments = serde_json::from_str::<Value>(&call.arguments).unwrap_or_default();
    let quoted = |key: &str| format!("'{}'", one_line(given(&arguments, key).unwrap_or_default(), MAX_SHOWN));
    let part = |key: &str, before: &str| {
        given(&arguments, key).filter(|t| !t.is_empty()).map(|_| format!(" {before} {}", quoted(key)))
    };
    let parts = |parts: &[(&str, &str)]| -> String {
        parts.iter().filter_map(|(key, before)| part(key, before)).collect()
    };
    match call.name.as_str() {
        CREATE_EVENT_TOOL => format!(
            "+ Create event {}{}",
            quoted("title"),
            parts(&[
                ("start", "from"),
                ("end", "to"),
                ("location", "at"),
                ("calendar", "in calendar"),
                ("notes", "with notes")
            ])
        ),
        CHANGE_EVENT_TOOL => {
            let changes: Vec<String> = ["title", "start", "end", "location", "notes"]
                .into_iter()
                .filter(|key| given(&arguments, key).is_some())
                .map(|key| format!("{key} {}", quoted(key)))
                .collect();
            let changes = if changes.is_empty() { "nothing".into() } else { changes.join(", ") };
            format!("Change event {}{}: {changes}", quoted("event"), parts(&[("on", "on")]))
        }
        DELETE_EVENT_TOOL => format!("- Delete event {}{}", quoted("event"), parts(&[("on", "on")])),
        other => format!("Run {other}"),
    }
}

/// Whether the model means this title: in any case, and as the calendar block writes it.
fn is_titled(event: &ListedEvent, wanted: &str) -> bool {
    let shown = |title: &str| one_line(title, MAX_TITLE).to_lowercase();
    shown(&event.event.title) == shown(wanted)
}

/// The Event as the model is told of it.
fn told(listed: &ListedEvent, zone: Tz) -> String {
    let span = Span::of(listed, zone);
    let line = event_line(&listed.event, zone);
    if !span.all_day {
        return format!("{line} (until {})", span.end.format("%Y-%m-%d %H:%M"));
    }
    let last = (span.end - Duration::seconds(1)).date();
    if last > span.start.date() { format!("{line} (through {last})") } else { line }
}

impl CalendarTools {
    pub fn new(
        calendars: Arc<dyn Calendars>,
        approvals: Arc<dyn ApprovalStore>,
        clock: Arc<dyn Clock>,
        settings: LiveSettings,
    ) -> Self {
        Self { calendars, approvals, clock, settings }
    }

    /// The tools the user left on.
    pub fn tools(&self) -> Vec<ModelTool> {
        let event = || text_property("The current title of the event");
        let on = || {
            text_property(
                "When the event starts now: its day as YYYY-MM-DD, or its start as YYYY-MM-DDTHH:MM when several that day have the title",
            )
        };
        let start = || {
            text_property("The start as YYYY-MM-DDTHH:MM on the user's clock, or YYYY-MM-DD for a whole day")
        };
        let location = || text_property("The place");
        let notes = || text_property("The notes");
        [
            tool(
                CREATE_EVENT_TOOL,
                "Put an event in the user's calendar, only when the user asks for one. It does not repeat and invites nobody.",
                json!({
                    "title": text_property("The event's title"),
                    "start": start(),
                    "end": text_property("The end, written as start is; for whole days the last day. Leave out for one hour or one day"),
                    "location": location(),
                    "notes": notes(),
                    "calendar": text_property("The name of an existing calendar to put it in; leave out for the user's first one"),
                }),
                &["title", "start"],
            ),
            tool(
                CHANGE_EVENT_TOOL,
                "Change an event in the user's calendar, only when the user asks. Leave out what stays the same: a new start without an end keeps the length. An empty location or notes removes it.",
                json!({
                    "event": event(),
                    "on": on(),
                    "title": text_property("The new title"),
                    "start": start(),
                    "end": text_property("The new end, written as start is; for whole days the last day"),
                    "location": location(),
                    "notes": notes(),
                }),
                &["event", "on"],
            ),
            tool(
                DELETE_EVENT_TOOL,
                "Delete an event from the user's calendar, only when the user asks for it to be deleted. It cannot be undone.",
                json!({ "event": event(), "on": on() }),
                &["event", "on"],
            ),
        ]
        .into_iter()
        .filter(|tool| self.offers(&tool.name))
        .collect()
    }

    /// True for each tool here, also one the user switched off.
    pub fn writes(tool: &str) -> bool {
        [CREATE_EVENT_TOOL, CHANGE_EVENT_TOOL, DELETE_EVENT_TOOL].contains(&tool)
    }

    /// Whether the Calendar is on (ADR 0069) and the user lets the assistant make this change.
    pub fn offers(&self, tool: &str) -> bool {
        let settings = self.settings.get();
        let writes = settings.calendar_writes;
        settings.calendar_enabled
            && match tool {
                CREATE_EVENT_TOOL => writes.create,
                CHANGE_EVENT_TOOL => writes.change,
                DELETE_EVENT_TOOL => writes.delete,
                _ => false,
            }
    }

    /// Whether the turn can hold the text of a Linked Event, which someone else may have written: the calendar block
    /// shows every Calendar the assistant reads. The Event writes of such a turn ask for an Approval.
    pub fn reads_linked(&self) -> Result<bool, StoreError> {
        Ok(self.calendars.calendars()?.iter().any(|c| c.assistant_reads && c.link.is_some()))
    }

    pub fn approval(
        &self,
        turn: &TurnInProgress<'_>,
        call: &ToolCall,
        group: Option<ApprovalId>,
    ) -> Result<Box<PendingApproval>, Box<ToolExchange>> {
        local_writes::request(turn, call, group, CALENDAR_APPROVAL, described, self.clock.now())
    }

    /// What the model is told about an Event write the user answered, after making it when they allowed it.
    pub async fn resolve(&self, pending: &PendingApproval) -> Result<ToolExchange, StoreError> {
        if let Some(settled) = local_writes::settled(pending) {
            return Ok(settled);
        }
        let answered = self.answer(pending.call.clone()).await?;
        self.approvals.record_result(pending.id, &answered.result)?;
        Ok(answered)
    }

    /// Makes the change the model asked for and says what came of it.
    pub async fn answer(&self, call: ToolCall) -> Result<ToolExchange, StoreError> {
        let not = if call.name == CREATE_EVENT_TOOL { "Not created" } else { "Not changed" };
        if !self.offers(&call.name) {
            return Ok(ToolExchange::told(call, format!("{not}: the user switched this off.")));
        }
        let arguments = serde_json::from_str::<Value>(&call.arguments).unwrap_or_default();
        let made = match call.name.as_str() {
            CREATE_EVENT_TOOL => self.create(&arguments).await,
            CHANGE_EVENT_TOOL => self.change(&arguments).await,
            _ => self.delete(&arguments).await,
        };
        let result = match made {
            Ok(result) => result,
            Err(Refused::Told(why)) => format!("{not}: {why}"),
            Err(Refused::Store(failed)) => return Err(failed),
        };
        Ok(ToolExchange::told(call, result))
    }

    /// The Calendars the model may write in: the Local ones the assistant reads.
    fn own(&self) -> Result<Vec<StoredCalendar>, StoreError> {
        Ok(self
            .calendars
            .calendars()?
            .into_iter()
            .filter(|c| c.assistant_reads && c.link.is_none() && c.writable)
            .collect())
    }

    async fn create(&self, arguments: &Value) -> Result<String, Refused> {
        let own = self.own()?;
        let calendar = match given(arguments, "calendar").filter(|n| !n.is_empty()) {
            None => own.first().ok_or("the user lets you read no calendar of their own.")?,
            Some(name) => {
                own.iter().find(|c| c.name.to_lowercase() == name.to_lowercase()).ok_or_else(|| {
                    let names: Vec<&str> = own.iter().map(|c| c.name.as_str()).collect();
                    format!("you can write in no calendar called {name}. You can in: {}.", names.join(", "))
                })?
            }
        };
        let start = when(arguments, "start")?.ok_or("give the start.")?;
        let span = Span::new(start, when(arguments, "end")?, None)?;
        let created = self
            .calendars
            .create_event(&EventInput {
                calendar_id: calendar.id.clone(),
                title: given(arguments, "title").unwrap_or_default().into(),
                start: span.written(span.start),
                end: span.written(span.end),
                all_day: span.all_day,
                location: given(arguments, "location").map(Into::into),
                notes: given(arguments, "notes").unwrap_or_default().into(),
            })
            .await?;
        Ok(format!("Created the event in {}: {}", calendar.name, told(&created, self.calendars.zone().await)))
    }

    async fn change(&self, arguments: &Value) -> Result<String, Refused> {
        if ["title", "start", "end", "location", "notes"].iter().all(|k| given(arguments, k).is_none()) {
            return Err("say what to change.".into());
        }
        let event = self.named(arguments).await?;
        let zone = self.calendars.zone().await;
        let now = Span::of(&event, zone);
        let start = when(arguments, "start")?.unwrap_or(now.starts());
        let length = (start.is_day() == now.all_day).then_some(now.end - now.start);
        let span = Span::new(start, when(arguments, "end")?, length)?;
        let title = given(arguments, "title").filter(|t| !t.is_empty()).unwrap_or(&event.event.title);
        let changed = self
            .calendars
            .edit_event(
                &event.id,
                &EventInput {
                    calendar_id: event.calendar_id.clone(),
                    title: title.into(),
                    start: span.written(span.start),
                    end: span.written(span.end),
                    all_day: span.all_day,
                    location: given(arguments, "location")
                        .or(event.event.location.as_deref())
                        .map(Into::into),
                    notes: given(arguments, "notes").unwrap_or(&event.notes).into(),
                },
            )
            .await?;
        Ok(format!("Changed the event to: {}", told(&changed, zone)))
    }

    async fn delete(&self, arguments: &Value) -> Result<String, Refused> {
        let event = self.named(arguments).await?;
        let deleted = self.calendars.delete_event(&event.id)?;
        Ok(format!("Deleted the event: {}", told(&deleted, self.calendars.zone().await)))
    }

    /// The one Local Event the arguments `event` and `on` name. Without `on` it is looked for from today on.
    async fn named(&self, arguments: &Value) -> Result<ListedEvent, Refused> {
        let title =
            given(arguments, "event").filter(|t| !t.is_empty()).ok_or("give the title of the event.")?;
        let on = when(arguments, "on")?;
        let zone = self.calendars.zone().await;
        let from = on.map_or_else(|| self.clock.now().with_timezone(&zone).date_naive(), When::day);
        let days = if on.is_some() { Days::new(1) } else { LOOK_AHEAD };
        let until = from.checked_add_days(days).ok_or("that day is out of range.")?;
        let own = self.own()?;
        let (found, others): (Vec<ListedEvent>, Vec<ListedEvent>) = self
            .calendars
            .events(Some((from, until)))
            .await?
            .into_iter()
            .filter(|e| is_titled(e, title))
            .partition(|e| own.iter().any(|c| c.id == e.calendar_id));
        let starts_then = |e: &&ListedEvent| {
            let start = Span::of(e, zone).starts();
            on.is_none_or(|on| if on.is_day() { start.day() == on.day() } else { start == on })
        };
        let named: Vec<&ListedEvent> = found.iter().filter(starts_then).collect();
        if let Some(first) = named.first()
            && named.iter().all(|e| {
                (&e.event, &e.notes, &e.calendar_id) == (&first.event, &first.notes, &first.calendar_id)
            })
        {
            // One, or copies of it in one calendar, of which any will do.
            return Ok((*first).clone());
        }
        if !found.is_empty() {
            let lines: Vec<String> = found.iter().take(10).map(|e| told(e, zone)).collect();
            return Err(format!(
                "these events are called {title}. Say which in `on`, with its day and time; if that does not tell them apart, the user can change the right one in the Calendar tab.\n{}",
                lines.join("\n")
            )
            .into());
        }
        let readable = self.calendars.calendars()?;
        if others.iter().any(|e| readable.iter().any(|c| c.id == e.calendar_id && c.assistant_reads)) {
            return Err("that event is in a calendar that is read-only here. Tell the user to change it where that calendar comes from.".into());
        }
        let span = on.map_or("from today on".to_string(), |on| format!("on {}", on.day()));
        Err(format!(
            "no event {span} is called {title}. Use the title and day of an event as the calendar shows them."
        )
        .into())
    }
}

/// Why a change was not made: what the model is told, or a failure of the store.
enum Refused {
    Told(String),
    Store(StoreError),
}

impl From<StoreError> for Refused {
    fn from(failed: StoreError) -> Self {
        Self::Store(failed)
    }
}

impl From<String> for Refused {
    fn from(why: String) -> Self {
        Self::Told(why)
    }
}

impl From<&str> for Refused {
    fn from(why: &str) -> Self {
        Self::Told(why.into())
    }
}

impl From<CalendarRefusal> for Refused {
    fn from(refusal: CalendarRefusal) -> Self {
        match refusal {
            CalendarRefusal::Store(failed) => Self::Store(failed),
            CalendarRefusal::Invalid(field) => format!("the {field} is missing or not valid.").into(),
            CalendarRefusal::NotFound => "it is gone.".into(),
            CalendarRefusal::ReadOnly | CalendarRefusal::LinkedCalendar | CalendarRefusal::LastCalendar => {
                "that calendar is read-only here.".into()
            }
        }
    }
}
