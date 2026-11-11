use std::sync::Arc;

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
}

#[async_trait]
impl CalendarEvents for CalendarService {
    async fn upcoming(&self) -> Upcoming {
        let settings = self.settings.get();
        let events =
            self.calendar.upcoming(self.clock.now(), settings.calendar_days).await.map(|mut events| {
                events.sort_by_key(|event| event.start);
                events
            });
        Upcoming { configured: self.calendar.enabled(), zone: settings.place.zone, events }
    }
}
