use std::sync::Arc;

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;

use crate::port::outbound::Calendar;
use crate::settings::LiveSettings;
use async_trait::async_trait;

/// The user's calendar behind its switch on the Features page (ADR 0069): while the switch is off it reads nothing and
/// says it is off, so the calendar block and the Rounds leave it out.
pub struct SwitchedCalendar {
    calendar: Arc<dyn Calendar>,
    settings: LiveSettings,
}

impl SwitchedCalendar {
    pub fn new(calendar: Arc<dyn Calendar>, settings: LiveSettings) -> Self {
        Self { calendar, settings }
    }
}

#[async_trait]
impl Calendar for SwitchedCalendar {
    fn enabled(&self) -> bool {
        self.settings.get().calendar_enabled && self.calendar.enabled()
    }

    async fn between(
        &self,
        now: DateTime<Utc>,
        from: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Option<Vec<pa_domain::calendar::CalendarEvent>> {
        if !self.settings.get().calendar_enabled {
            return None;
        }
        self.calendar.between(now, from, until).await
    }
}

/// Midnight of `day` in `zone`; the first instant after a gap when summer time skips midnight.
pub(crate) fn midnight(zone: Tz, day: NaiveDate) -> DateTime<Utc> {
    let mut at = day.and_hms_opt(0, 0, 0).expect("midnight exists");
    loop {
        if let Some(found) = zone.from_local_datetime(&at).earliest() {
            return found.with_timezone(&Utc);
        }
        at += chrono::Duration::minutes(1);
    }
}
