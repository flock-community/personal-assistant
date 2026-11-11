use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;

use crate::port::inbound::{CalendarEvents, Upcoming};
use crate::port::outbound::{Calendar, Clock};

/// The events the calendar block shows the model (ADR 0023), listed for the user.
pub struct CalendarService {
    calendar: Arc<dyn Calendar>,
    clock: Arc<dyn Clock>,
    days: u32,
    zone: Tz,
}

impl CalendarService {
    pub fn new(calendar: Arc<dyn Calendar>, clock: Arc<dyn Clock>, days: u32, zone: Tz) -> Self {
        Self { calendar, clock, days, zone }
    }

    /// Midnight of `day` in the zone; the first instant after a gap when summer time skips midnight.
    fn midnight(&self, day: NaiveDate) -> DateTime<Utc> {
        let wall = day.and_hms_opt(0, 0, 0).expect("midnight exists");
        let mut at = wall;
        loop {
            if let Some(found) = self.zone.from_local_datetime(&at).earliest() {
                return found.with_timezone(&Utc);
            }
            at += chrono::Duration::minutes(1);
        }
    }

    fn listing(&self, events: Option<Vec<pa_domain::calendar::CalendarEvent>>) -> Upcoming {
        let events = events.map(|mut events| {
            events.sort_by_key(|event| event.start);
            events
        });
        Upcoming { configured: self.calendar.enabled(), zone: self.zone, events }
    }
}

#[async_trait]
impl CalendarEvents for CalendarService {
    async fn upcoming(&self) -> Upcoming {
        self.listing(self.calendar.upcoming(self.clock.now(), self.days).await)
    }

    async fn between(&self, from: NaiveDate, until: NaiveDate) -> Upcoming {
        let events = self.calendar.between(self.clock.now(), self.midnight(from), self.midnight(until)).await;
        self.listing(events)
    }
}
