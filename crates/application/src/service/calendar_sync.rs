//! The Calendars in the store (ADR 0077): the read the model, a Round and the clients take, and the Sync that keeps
//! each Linked Calendar in agreement with its calendar at a Connector.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use pa_domain::calendar::CalendarEvent;

use crate::port::outbound::{
    Calendar, CalendarStore, Clock, EventWindow, ExtensionError, RegisteredCalendarExtension, StoreError,
};

/// How far back and ahead the store keeps occurrences.
const KEPT: Duration = Duration::days(365);

/// The Events of the store as the read port gives them. With `assistant_only`, only the Calendars the assistant reads.
pub struct StoredCalendars {
    store: Arc<dyn CalendarStore>,
    assistant_only: bool,
}

impl StoredCalendars {
    pub fn new(store: Arc<dyn CalendarStore>, assistant_only: bool) -> Self {
        Self { store, assistant_only }
    }
}

#[async_trait]
impl Calendar for StoredCalendars {
    /// On when a Calendar is linked or holds an Event, so a user who has neither gets no calendar block.
    fn enabled(&self) -> bool {
        self.store.calendars().is_ok_and(|calendars| calendars.iter().any(|c| c.link.is_some()))
            || self
                .store
                .events_between(DateTime::UNIX_EPOCH, DateTime::<Utc>::MAX_UTC, self.assistant_only)
                .is_ok_and(|events| !events.is_empty())
    }

    async fn between(
        &self,
        _: DateTime<Utc>,
        from: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Option<Vec<CalendarEvent>> {
        match self.store.events_between(from, until, self.assistant_only) {
            Ok(events) => Some(events),
            Err(error) => {
                tracing::warn!(error = error.0, "the calendar could not be read");
                None
            }
        }
    }
}

/// The Sync of the calendar Extensions. No Connector sends a notice, so it runs on an interval (ADR 0077).
pub struct CalendarSync {
    store: Arc<dyn CalendarStore>,
    clock: Arc<dyn Clock>,
    extensions: Vec<RegisteredCalendarExtension>,
}

impl CalendarSync {
    pub fn new(
        store: Arc<dyn CalendarStore>,
        clock: Arc<dyn Clock>,
        extensions: Vec<RegisteredCalendarExtension>,
    ) -> Self {
        Self { store, clock, extensions }
    }

    /// One Sync of every Extension. A failure is logged by kind and leaves that Extension's Calendars as they were.
    pub async fn run(&self) {
        let now = self.clock.now();
        let window = EventWindow { from: now - KEPT, until: now + KEPT };
        for extension in &self.extensions {
            if let Err(error) = self.sync(extension, window).await {
                tracing::warn!(extension = extension.description.id, error, "a calendar Sync failed");
            }
        }
    }

    async fn sync(&self, extension: &RegisteredCalendarExtension, window: EventWindow) -> Result<(), String> {
        let listed = extension.client.calendars().await.map_err(|e| e.0)?;
        let calendars = self.store.put_linked_calendars(&extension.description.id, &listed).map_err(store)?;
        // Each call names an id this Extension listed, so it reaches no other Calendar.
        for calendar in calendars {
            let (_, external_id) = calendar.link.as_ref().expect("a linked calendar");
            let point = self.store.event_point(&calendar.id).map_err(store)?;
            let changes = match extension.client.changes(external_id, point.as_deref(), window).await {
                Err(e) if e.is_expired_point() => extension.client.changes(external_id, None, window).await,
                other => other,
            };
            match changes {
                Ok(changes) => {
                    self.store.apply_event_changes(&calendar.id, window, &changes).map_err(store)?
                }
                // Stale events are better than none: the stored ones stay (ADR 0023).
                Err(ExtensionError(cause)) => {
                    tracing::warn!(
                        extension = extension.description.id,
                        cause,
                        "a calendar could not be read"
                    );
                }
            }
        }
        Ok(())
    }
}

fn store(error: StoreError) -> String {
    error.0
}
