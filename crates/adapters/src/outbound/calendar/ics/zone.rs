//! The zone a TZID names: an IANA name from the bundled database, a Windows name mapped to its IANA zone, or else the
//! calendar's own VTIMEZONE of that name, evaluated from its STANDARD and DAYLIGHT observances.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use rrule::{RRule, Unvalidated};

use super::{Line, walk, windows};

#[derive(Clone, Debug)]
pub(super) enum Zone {
    Iana(Tz),
    Defined(Arc<Definition>),
}

impl PartialEq for Zone {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Zone::Iana(a), Zone::Iana(b)) => a == b,
            (Zone::Defined(a), Zone::Defined(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl Zone {
    pub(super) fn named(name: &str, defined: &Definitions) -> Option<Zone> {
        name.parse::<Tz>()
            .ok()
            .or_else(|| windows::iana(name)?.parse().ok())
            .map(Zone::Iana)
            .or_else(|| defined.get(name).cloned().map(Zone::Defined))
    }

    /// The instant of a wall time in this zone. A wall time an IANA zone skips has none.
    pub(super) fn utc(&self, wall: NaiveDateTime) -> Option<DateTime<Utc>> {
        match self {
            Zone::Iana(tz) => tz.from_local_datetime(&wall).earliest().map(|at| at.with_timezone(&Utc)),
            Zone::Defined(definition) => Some(definition.utc(wall)),
        }
    }

    pub(super) fn wall(&self, at: DateTime<Utc>) -> NaiveDateTime {
        match self {
            Zone::Iana(tz) => at.with_timezone(tz).naive_local(),
            Zone::Defined(definition) => at.naive_utc() + seconds(definition.offset_at(at)),
        }
    }
}

pub(super) type Definitions = HashMap<String, Arc<Definition>>;

/// The VTIMEZONEs of the calendar by TZID.
pub(super) fn definitions(lines: &[Line<'_>]) -> Definitions {
    let mut definitions = Definitions::new();
    let mut name = String::new();
    let mut observances = Vec::new();
    let mut observance = Observance::default();
    walk(lines, |stack, line| {
        let inside = stack.len() >= 2 && stack[stack.len() - 2] == "VTIMEZONE";
        match (stack.last().map(String::as_str), line.name.as_str()) {
            (Some("VTIMEZONE"), "BEGIN") => {
                name.clear();
                observances.clear();
            }
            (Some("VTIMEZONE"), "TZID") => name = line.value.trim().to_string(),
            (Some("VTIMEZONE"), "END") if !name.is_empty() => {
                definitions.insert(
                    std::mem::take(&mut name),
                    Arc::new(Definition::new(std::mem::take(&mut observances))),
                );
            }
            (Some("STANDARD" | "DAYLIGHT"), property) if inside => match property {
                "BEGIN" => observance = Observance::default(),
                "END" => observances.push(std::mem::take(&mut observance)),
                "DTSTART" => observance.start = wall_time(line.value),
                "TZOFFSETFROM" => observance.from = offset(line.value).unwrap_or_default(),
                "TZOFFSETTO" => observance.to = offset(line.value).unwrap_or_default(),
                "RRULE" => observance.rrule = Some(line.value.to_string()),
                "RDATE" => observance.rdates.extend(line.value.split(',').filter_map(wall_time)),
                _ => {}
            },
            _ => {}
        }
    });
    definitions
}

fn wall_time(value: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(value.trim().trim_end_matches('Z'), "%Y%m%dT%H%M%S").ok()
}

/// `+0130` or `-013045` in seconds east of UTC.
fn offset(value: &str) -> Option<i32> {
    let value = value.trim();
    let (sign, digits) = match value.split_at_checked(1)? {
        ("+", digits) => (1, digits),
        ("-", digits) => (-1, digits),
        _ => return None,
    };
    if !matches!(digits.len(), 4 | 6) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let part =
        |range: std::ops::Range<usize>| digits.get(range).and_then(|d| d.parse::<i32>().ok()).unwrap_or(0);
    Some(sign * (part(0..2) * 3600 + part(2..4) * 60 + part(4..6)))
}

fn seconds(offset: i32) -> Duration {
    Duration::seconds(i64::from(offset))
}

/// One STANDARD or DAYLIGHT block: from each onset, wall times are `to` seconds east of UTC. The onsets are DTSTART,
/// the RRULE's recurrences of it and the RDATEs, in the wall time of `from`.
#[derive(Debug, Default)]
struct Observance {
    start: Option<NaiveDateTime>,
    from: i32,
    to: i32,
    rrule: Option<String>,
    rdates: Vec<NaiveDateTime>,
}

impl Observance {
    fn onsets(&self, until: DateTime<Utc>) -> Vec<(DateTime<Utc>, i32)> {
        let Some(start) = self.start else { return Vec::new() };
        let last = until.naive_utc() + seconds(self.from);
        let mut walls: Vec<NaiveDateTime> =
            std::iter::once(start).chain(self.rdates.iter().copied()).collect();
        if let Some(rule) = &self.rrule {
            walls.extend(recurrences(rule, start, last, self.from));
        }
        walls
            .into_iter()
            .filter(|wall| *wall <= last)
            .map(|wall| (wall.and_utc() - seconds(self.from), self.to))
            .collect()
    }
}

/// The recurrences of a rule over wall times, computed as if the wall times were UTC so that no zone's rules interfere.
fn recurrences(rule: &str, start: NaiveDateTime, last: NaiveDateTime, from: i32) -> Vec<NaiveDateTime> {
    let frame = |wall: NaiveDateTime| wall.and_utc().with_timezone(&rrule::Tz::UTC);
    let Ok(mut rule) = rule.parse::<RRule<Unvalidated>>() else { return Vec::new() };
    if let Some(until) = rule.get_until().copied() {
        let wall = if until.timezone() == rrule::Tz::LOCAL {
            until.naive_local()
        } else {
            until.naive_utc() + seconds(from)
        };
        rule = rule.until(frame(wall));
    }
    let Ok(set) = rule.build(frame(start)) else { return Vec::new() };
    set.before(frame(last)).all(u16::MAX).dates.into_iter().map(|at| at.naive_utc()).collect()
}

/// A VTIMEZONE. Its onsets are computed once for fifty years past the latest instant asked about.
#[derive(Debug)]
pub(super) struct Definition {
    observances: Vec<Observance>,
    before_first: i32,
    transitions: Mutex<Transitions>,
}

#[derive(Debug, Default)]
struct Transitions {
    until: Option<DateTime<Utc>>,
    onsets: Vec<(DateTime<Utc>, i32)>,
}

impl Definition {
    fn new(observances: Vec<Observance>) -> Self {
        let before_first =
            observances.iter().filter_map(|o| Some((o.start?, o.from))).min().map_or(0, |(_, from)| from);
        Self { observances, before_first, transitions: Mutex::default() }
    }

    fn offset_at(&self, at: DateTime<Utc>) -> i32 {
        let mut transitions = self.transitions.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if transitions.until.is_none_or(|until| at > until) {
            let until = at + Duration::days(366 * 50);
            let mut onsets: Vec<(DateTime<Utc>, i32)> =
                self.observances.iter().flat_map(|o| o.onsets(until)).collect();
            onsets.sort();
            *transitions = Transitions { until: Some(until), onsets };
        }
        match transitions.onsets.partition_point(|(onset, _)| *onset <= at) {
            0 => self.before_first,
            after => transitions.onsets[after - 1].1,
        }
    }

    /// The earliest instant whose wall time this is. A wall time the change to summer time skips is read with the
    /// offset before the change (RFC 5545, 3.3.5).
    fn utc(&self, wall: NaiveDateTime) -> DateTime<Utc> {
        let naive = wall.and_utc();
        let mut offsets: Vec<i32> = self.observances.iter().flat_map(|o| [o.from, o.to]).collect();
        offsets.sort_unstable_by(|a, b| b.cmp(a));
        offsets.dedup();
        offsets
            .into_iter()
            .map(|offset| (naive - seconds(offset), offset))
            .find(|(at, offset)| self.offset_at(*at) == *offset)
            .map_or_else(|| naive - seconds(self.offset_at(naive - Duration::days(1))), |(at, _)| at)
    }
}
