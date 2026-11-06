use std::sync::Arc;

use async_trait::async_trait;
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
}

#[async_trait]
impl CalendarEvents for CalendarService {
    async fn upcoming(&self) -> Upcoming {
        let events = self.calendar.upcoming(self.clock.now(), self.days).await.map(|mut events| {
            events.sort_by_key(|event| event.start);
            events
        });
        Upcoming { configured: self.calendar.enabled(), zone: self.zone, events }
    }
}
