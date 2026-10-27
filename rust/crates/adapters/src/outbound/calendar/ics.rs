//! A reader of the ICS text a calendar's secret address returns: the VEVENTs with their recurrence, expanded by
//! RRULE, RDATE and EXDATE, an occurrence moved or cancelled by a RECURRENCE-ID applied, and TZID resolved. It never
//! fetches time zone definitions: names resolve against the bundled database.

use std::collections::HashSet;

use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use pa_domain::calendar::CalendarEvent;
use rrule::{RRule, RRuleSet, Unvalidated};

/// A start or end as the ICS text gives it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum When {
    Date(NaiveDate),
    Utc(DateTime<Utc>),
    Zoned(NaiveDateTime, Tz),
    Floating(NaiveDateTime),
}

impl When {
    fn instant(self, zone: Tz) -> Option<DateTime<Utc>> {
        let local =
            |at: NaiveDateTime, tz: Tz| tz.from_local_datetime(&at).earliest().map(|t| t.with_timezone(&Utc));
        match self {
            When::Date(day) => local(day.and_hms_opt(0, 0, 0)?, zone),
            When::Utc(at) => Some(at),
            When::Zoned(at, tz) => local(at, tz),
            When::Floating(at) => local(at, zone),
        }
    }

    /// The zone the recurrence is computed in: an all-day date and a floating time are in the configured zone.
    fn zone(self, zone: Tz) -> Tz {
        match self {
            When::Zoned(_, tz) => tz,
            When::Utc(_) => Tz::UTC,
            When::Date(_) | When::Floating(_) => zone,
        }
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

/// The VEVENTs of an ICS text. An alarm inside an event is a component of that event, not an event. Text that is not
/// a calendar is an error.
pub fn parse_ics(text: &str) -> Result<Vec<IcsEvent>, String> {
    let unfolded = text.replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "");
    if !unfolded.trim_start().starts_with("BEGIN:VCALENDAR") {
        return Err("not an ICS calendar".into());
    }
    let mut events = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    let mut event = IcsEvent::default();
    for line in unfolded.lines().filter(|l| !l.trim().is_empty()) {
        let Some((head, value)) = split_value(line) else { continue };
        let mut parts = head.split(';');
        let name = parts.next().unwrap_or_default().to_ascii_uppercase();
        let params: Vec<(String, String)> = parts
            .filter_map(|p| p.split_once('='))
            .map(|(k, v)| (k.to_ascii_uppercase(), v.trim_matches('"').to_string()))
            .collect();
        match name.as_str() {
            "BEGIN" => {
                if value.eq_ignore_ascii_case("VEVENT") {
                    event = IcsEvent::default();
                }
                stack.push(value.to_ascii_uppercase());
                continue;
            }
            "END" => {
                if stack.pop().as_deref() == Some("VEVENT") {
                    events.push(std::mem::take(&mut event));
                }
                continue;
            }
            _ => {}
        }
        if stack.last().map(String::as_str) != Some("VEVENT") {
            continue;
        }
        let when = || when(&params, value);
        match name.as_str() {
            "UID" => event.uid = Some(value.to_string()),
            "SUMMARY" => event.summary = unescape(value),
            "LOCATION" => event.location = Some(unescape(value)),
            "STATUS" => event.cancelled = value.eq_ignore_ascii_case("CANCELLED"),
            "DTSTART" => event.start = when(),
            "DTEND" => event.end = when(),
            "RRULE" => event.rrule = Some(value.to_string()),
            "RECURRENCE-ID" => event.recurrence_id = when(),
            "RDATE" => event.rdates.extend(value.split(',').filter_map(|v| self::when(&params, v))),
            "EXDATE" => event.exdates.extend(value.split(',').filter_map(|v| self::when(&params, v))),
            _ => {}
        }
    }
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

fn when(params: &[(String, String)], value: &str) -> Option<When> {
    let value = value.trim();
    let param = |name: &str| params.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str());
    if param("VALUE") == Some("DATE") || value.len() == 8 {
        return NaiveDate::parse_from_str(value, "%Y%m%d").ok().map(When::Date);
    }
    if let Some(utc) = value.strip_suffix('Z') {
        return NaiveDateTime::parse_from_str(utc, "%Y%m%dT%H%M%S").ok().map(|at| When::Utc(at.and_utc()));
    }
    let at = NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S").ok()?;
    Some(match param("TZID").and_then(|name| name.parse::<Tz>().ok()) {
        Some(tz) => When::Zoned(at, tz),
        None => When::Floating(at),
    })
}

/// The occurrences of the events that overlap `from` to `until`, soonest first. A recurring event is expanded by its
/// RRULE, RDATE and EXDATE. An occurrence moved or cancelled by an event with the same UID and a RECURRENCE-ID is
/// replaced by that event. A cancelled event is left out, and so is an event whose dates do not parse. A floating
/// time or an all-day date is in `zone`.
pub fn occurrences(
    events: &[IcsEvent],
    from: DateTime<Utc>,
    until: DateTime<Utc>,
    zone: Tz,
) -> Vec<CalendarEvent> {
    let overridden: HashSet<(Option<&str>, DateTime<Utc>)> =
        events.iter().filter_map(|e| Some((e.uid.as_deref(), e.recurrence_id?.instant(zone)?))).collect();
    let mut found: Vec<CalendarEvent> = events
        .iter()
        .filter(|e| !e.cancelled)
        .flat_map(|e| occurrences_of(e, &overridden, from, until, zone).unwrap_or_default())
        .collect();
    found.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| a.title.cmp(&b.title)));
    found
}

fn occurrences_of(
    event: &IcsEvent,
    overridden: &HashSet<(Option<&str>, DateTime<Utc>)>,
    from: DateTime<Utc>,
    until: DateTime<Utc>,
    zone: Tz,
) -> Option<Vec<CalendarEvent>> {
    let start = event.start?;
    let first = start.instant(zone)?;
    let length = match (event.end.and_then(|e| e.instant(zone)), start) {
        (Some(end), _) if end > first => end - first,
        (_, When::Date(_)) => Duration::days(1),
        _ => Duration::zero(),
    };
    let master = event.recurrence_id.is_none();
    let starts: Vec<DateTime<Utc>> = match event.rrule.as_deref().filter(|_| master) {
        None => std::iter::once(first).chain(event.rdates.iter().filter_map(|d| d.instant(zone))).collect(),
        Some(rule) => expand(rule, event, start.zone(zone), first, from - length, until, zone)?,
    };
    Some(
        starts
            .into_iter()
            .filter(|at| !(master && overridden.contains(&(event.uid.as_deref(), *at))))
            .filter(|at| *at < until && (*at + length > from || (length.is_zero() && *at >= from)))
            .map(|at| CalendarEvent {
                title: event.summary.clone(),
                start: at,
                all_day: matches!(start, When::Date(_)),
                location: event.location.clone().filter(|l| !l.is_empty()),
            })
            .collect(),
    )
}

fn expand(
    rule: &str,
    event: &IcsEvent,
    tz: Tz,
    first: DateTime<Utc>,
    after: DateTime<Utc>,
    before: DateTime<Utc>,
    zone: Tz,
) -> Option<Vec<DateTime<Utc>>> {
    let in_tz = |at: DateTime<Utc>| at.with_timezone(&rrule::Tz::Tz(tz));
    let rrule: RRule<Unvalidated> = rule.parse().ok()?;
    let mut set: RRuleSet = rrule.build(in_tz(first)).ok()?;
    for rdate in event.rdates.iter().filter_map(|d| d.instant(zone)) {
        set = set.rdate(in_tz(rdate));
    }
    for exdate in event.exdates.iter().filter_map(|d| d.instant(zone)) {
        set = set.exdate(in_tz(exdate));
    }
    let result = set.after(in_tz(after - Duration::seconds(1))).before(in_tz(before)).all(1_000);
    Some(result.dates.into_iter().map(|at| at.with_timezone(&Utc)).collect())
}
