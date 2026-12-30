//! A reader of the ICS text a calendar's secret address returns: the VEVENTs with their recurrence, expanded by
//! RRULE, RDATE and EXDATE, an occurrence moved or cancelled by a RECURRENCE-ID applied, and TZID resolved. It never
//! fetches time zone definitions: a TZID is an IANA name of the bundled database, a Windows name mapped to one, or a
//! VTIMEZONE of the calendar itself; a name none of them knows is a floating time.

mod windows;
mod zone;

use std::collections::HashSet;

use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, Utc};
use chrono_tz::Tz;
use pa_domain::calendar::CalendarEvent;
use rrule::{RRule, RRuleSet, Unvalidated};

use zone::{Definitions, Zone};

/// A start or end as the ICS text gives it.
#[derive(Clone, Debug, PartialEq)]
enum When {
    Date(NaiveDate),
    Utc(DateTime<Utc>),
    Zoned(NaiveDateTime, Zone),
    Floating(NaiveDateTime),
}

impl When {
    /// The wall time and the zone it is in: an all-day date and a floating time are in the configured zone.
    fn wall(&self, zone: &Zone) -> Option<(NaiveDateTime, Zone)> {
        Some(match self {
            When::Date(day) => (day.and_hms_opt(0, 0, 0)?, zone.clone()),
            When::Utc(at) => (at.naive_utc(), Zone::Iana(Tz::UTC)),
            When::Zoned(at, tz) => (*at, tz.clone()),
            When::Floating(at) => (*at, zone.clone()),
        })
    }

    fn instant(&self, zone: &Zone) -> Option<DateTime<Utc>> {
        let (wall, tz) = self.wall(zone)?;
        tz.utc(wall)
    }
}

/// One VEVENT as the text gives it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IcsEvent {
    uid: Option<String>,
    summary: String,
    location: Option<String>,
    cancelled: bool,
    start: Option<When>,
    end: Option<When>,
    rrule: Option<String>,
    rdates: Vec<When>,
    exdates: Vec<When>,
    recurrence_id: Option<When>,
}

/// One content line: the property name, its parameters and its value.
struct Line<'a> {
    name: String,
    params: Vec<(String, String)>,
    value: &'a str,
}

impl<'a> Line<'a> {
    fn parse(line: &'a str) -> Option<Self> {
        let (head, value) = split_value(line)?;
        let mut parts = head.split(';');
        let name = parts.next().unwrap_or_default().to_ascii_uppercase();
        let params = parts
            .filter_map(|p| p.split_once('='))
            .map(|(k, v)| (k.to_ascii_uppercase(), v.trim_matches('"').to_string()))
            .collect();
        Some(Self { name, params, value })
    }

    fn param(&self, name: &str) -> Option<&str> {
        self.params.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

/// Visits every line with the components it is in, innermost last; a BEGIN or END line is inside the component it
/// opens or closes.
fn walk<'a>(lines: &[Line<'a>], mut visit: impl FnMut(&[String], &Line<'a>)) {
    let mut stack: Vec<String> = Vec::new();
    for line in lines {
        match line.name.as_str() {
            "BEGIN" => {
                stack.push(line.value.trim().to_ascii_uppercase());
                visit(&stack, line);
            }
            "END" => {
                visit(&stack, line);
                stack.pop();
            }
            _ => visit(&stack, line),
        }
    }
}

/// The VEVENTs of an ICS text. An alarm inside an event is a component of that event, not an event. Text that is not
/// a calendar is an error.
pub fn parse_ics(text: &str) -> Result<Vec<IcsEvent>, String> {
    let unfolded = text.replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "");
    if !unfolded.trim_start().starts_with("BEGIN:VCALENDAR") {
        return Err("not an ICS calendar".into());
    }
    let lines: Vec<Line<'_>> =
        unfolded.lines().filter(|l| !l.trim().is_empty()).filter_map(Line::parse).collect();
    let zones = zone::definitions(&lines);
    let mut events = Vec::new();
    let mut event = IcsEvent::default();
    walk(&lines, |stack, line| {
        if stack.last().map(String::as_str) != Some("VEVENT") {
            return;
        }
        let value = line.value;
        let when = || when(line, value, &zones);
        let list = || value.split(',').filter_map(|v| self::when(line, v, &zones));
        match line.name.as_str() {
            "BEGIN" => event = IcsEvent::default(),
            "END" => events.push(std::mem::take(&mut event)),
            "UID" => event.uid = Some(value.to_string()),
            "SUMMARY" => event.summary = unescape(value),
            "LOCATION" => event.location = Some(unescape(value)),
            "STATUS" => event.cancelled = value.eq_ignore_ascii_case("CANCELLED"),
            "DTSTART" => event.start = when(),
            "DTEND" => event.end = when(),
            "RRULE" => event.rrule = Some(value.to_string()),
            "RECURRENCE-ID" => event.recurrence_id = when(),
            "RDATE" => event.rdates.extend(list()),
            "EXDATE" => event.exdates.extend(list()),
            _ => {}
        }
    });
    Ok(events)
}

// The value starts after the first colon that is not inside a quoted parameter.
fn split_value(line: &str) -> Option<(&str, &str)> {
    let mut quoted = false;
    for (index, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ':' if !quoted => return Some((&line[..index], &line[index + 1..])),
            _ => {}
        }
    }
    None
}

fn unescape(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            text.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => text.push('\n'),
            Some(other) => text.push(other),
            None => {}
        }
    }
    text
}

fn when(line: &Line<'_>, value: &str, zones: &Definitions) -> Option<When> {
    let value = value.trim();
    if line.param("VALUE") == Some("DATE") || value.len() == 8 {
        return NaiveDate::parse_from_str(value, "%Y%m%d").ok().map(When::Date);
    }
    if let Some(utc) = value.strip_suffix('Z') {
        return NaiveDateTime::parse_from_str(utc, "%Y%m%dT%H%M%S").ok().map(|at| When::Utc(at.and_utc()));
    }
    let at = NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S").ok()?;
    Some(match line.param("TZID").and_then(|name| Zone::named(name, zones)) {
        Some(tz) => When::Zoned(at, tz),
        None => When::Floating(at),
    })
}

/// The occurrences of the events that overlap `from` to `until`, soonest first. A recurring event is expanded by its
/// RRULE, RDATE and EXDATE, over wall times in its own zone. An occurrence moved or cancelled by an event with the
/// same UID and a RECURRENCE-ID is replaced by that event. A cancelled event is left out, and so is an event whose
/// dates do not parse. A floating time or an all-day date is in `zone`.
pub fn occurrences(
    events: &[IcsEvent],
    from: DateTime<Utc>,
    until: DateTime<Utc>,
    zone: Tz,
) -> Vec<CalendarEvent> {
    let mut found: Vec<CalendarEvent> =
        named_occurrences(events, from, until, zone).into_iter().map(|occurrence| occurrence.event).collect();
    found.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| a.title.cmp(&b.title)));
    found
}

/// One occurrence with what names it at the Connector: the UID of its VEVENT, and for one of a series, that UID as the
/// series and the start the rule gave it.
#[derive(Clone, Debug, PartialEq)]
pub struct Occurrence {
    pub uid: Option<String>,
    pub series: Option<String>,
    pub original_start: Option<DateTime<Utc>>,
    pub event: CalendarEvent,
}

/// As `occurrences`, with the UID and series of each, in the order of the text.
pub fn named_occurrences(
    events: &[IcsEvent],
    from: DateTime<Utc>,
    until: DateTime<Utc>,
    zone: Tz,
) -> Vec<Occurrence> {
    let zone = Zone::Iana(zone);
    let overridden: HashSet<(Option<&str>, DateTime<Utc>)> = events
        .iter()
        .filter_map(|e| Some((e.uid.as_deref(), e.recurrence_id.as_ref()?.instant(&zone)?)))
        .collect();
    events
        .iter()
        .filter(|e| !e.cancelled)
        .flat_map(|e| occurrences_of(e, &overridden, from, until, &zone).unwrap_or_default())
        .collect()
}

fn occurrences_of(
    event: &IcsEvent,
    overridden: &HashSet<(Option<&str>, DateTime<Utc>)>,
    from: DateTime<Utc>,
    until: DateTime<Utc>,
    zone: &Zone,
) -> Option<Vec<Occurrence>> {
    let start = event.start.as_ref()?;
    let (wall, tz) = start.wall(zone)?;
    let first = tz.utc(wall)?;
    let length = match (event.end.as_ref().and_then(|e| e.instant(zone)), start) {
        (Some(end), _) if end > first => end - first,
        (_, When::Date(_)) => Duration::days(1),
        _ => Duration::zero(),
    };
    let master = event.recurrence_id.is_none();
    let starts: Vec<DateTime<Utc>> = match event.rrule.as_deref().filter(|_| master) {
        None => std::iter::once(first).chain(event.rdates.iter().filter_map(|d| d.instant(zone))).collect(),
        Some(rule) => expand(rule, event, wall, &tz, from - length, until, zone)?,
    };
    Some(
        starts
            .into_iter()
            .filter(|at| !(master && overridden.contains(&(event.uid.as_deref(), *at))))
            .filter(|at| *at < until && (*at + length > from || (length.is_zero() && *at >= from)))
            .map(|at| {
                let repeats = event.rrule.is_some() || event.recurrence_id.is_some();
                let original = match &event.recurrence_id {
                    Some(id) => id.instant(zone),
                    None => Some(at),
                };
                Occurrence {
                    uid: event.uid.clone(),
                    series: event.uid.clone().filter(|_| repeats),
                    original_start: original.filter(|_| repeats),
                    event: CalendarEvent {
                        title: event.summary.clone(),
                        start: at,
                        end: at + length,
                        all_day: matches!(start, When::Date(_)),
                        location: event.location.clone().filter(|l| !l.is_empty()),
                    },
                }
            })
            .collect(),
    )
}

/// The recurrences are computed over wall times in `tz`, as if they were UTC, and only then placed in `tz`: a rule
/// repeats a wall time across a change to or from summer time, and a VTIMEZONE is not a zone the rule engine knows.
fn expand(
    rule: &str,
    event: &IcsEvent,
    start: NaiveDateTime,
    tz: &Zone,
    after: DateTime<Utc>,
    before: DateTime<Utc>,
    zone: &Zone,
) -> Option<Vec<DateTime<Utc>>> {
    let frame = |wall: NaiveDateTime| wall.and_utc().with_timezone(&rrule::Tz::UTC);
    let wall_of = |when: &When| when.instant(zone).map(|at| frame(tz.wall(at)));
    let mut rrule: RRule<Unvalidated> = rule.parse().ok()?;
    if let Some(until) = rrule.get_until().copied() {
        let wall = if until.timezone() == rrule::Tz::LOCAL {
            until.naive_local()
        } else {
            tz.wall(until.with_timezone(&Utc))
        };
        rrule = rrule.until(frame(wall));
    }
    let mut set: RRuleSet = rrule.build(frame(start)).ok()?;
    for rdate in event.rdates.iter().filter_map(wall_of) {
        set = set.rdate(rdate);
    }
    for exdate in event.exdates.iter().filter_map(wall_of) {
        set = set.exdate(exdate);
    }
    let margin = Duration::days(2);
    let result = set.after(frame(tz.wall(after) - margin)).before(frame(tz.wall(before) + margin)).all(1_000);
    Some(result.dates.into_iter().filter_map(|at| tz.utc(at.naive_utc())).collect())
}
