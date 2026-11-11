use std::sync::Arc;

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;

use crate::port::inbound::{CalendarEvents, Upcoming};
use crate::port::outbound::{Calendar, Clock};
use crate::settings::LiveSettings;
use async_trait::async_trait;

/// The events the calendar block shows the model (ADR 0023), listed for the user.
pub struct CalendarService {
    calendar: Arc<dyn Calendar>,
    clock: Arc<dyn Clock>,
    settings: LiveSettings,
}

impl CalendarService {
    pub fn new(calendar: Arc<dyn Calendar>, clock: Arc<dyn Clock>, settings: LiveSettings) -> Self {
        Self { calendar, clock, settings }
    }

    fn listing(&self, zone: Tz, events: Option<Vec<pa_domain::calendar::CalendarEvent>>) -> Upcoming {
        let events = events.map(|mut events| {
            events.sort_by_key(|event| event.start);
            events
        });
        Upcoming { configured: self.calendar.enabled(), zone, events }
    }
}

/// Midnight of `day` in `zone`; the first instant after a gap when summer time skips midnight.
fn midnight(zone: Tz, day: NaiveDate) -> DateTime<Utc> {
    let mut at = day.and_hms_opt(0, 0, 0).expect("midnight exists");
    loop {
        if let Some(found) = zone.from_local_datetime(&at).earliest() {
            return found.with_timezone(&Utc);
        }
        at += chrono::Duration::minutes(1);
    }
}

#[async_trait]
impl CalendarEvents for CalendarService {
    async fn upcoming(&self) -> Upcoming {
        let settings = self.settings.get();
        let events = self.calendar.upcoming(self.clock.now(), settings.calendar_days).await;
        self.listing(settings.place.zone, events)
    }

    async fn between(&self, from: NaiveDate, until: NaiveDate) -> Upcoming {
        let zone = self.settings.get().place.zone;
        let events =
            self.calendar.between(self.clock.now(), midnight(zone, from), midnight(zone, until)).await;
        self.listing(zone, events)
    }
}
