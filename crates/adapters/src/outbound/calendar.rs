//! The calendar Extension for ICS addresses (ADR 0023, ADR 0077): it serves one calendar for each secret address the
//! user added, each read with one fixed GET that carries nothing from the conversation. An address is a credential, so
//! no log line and no error names one. Each GET reaches only the origin of its address (ADR 0031), over HTTPS, and does
//! not follow redirects. An address cannot be written: the writes of the contract are refused.

mod ics;

use std::sync::Arc;
use std::time::Duration as StdDuration;

use async_trait::async_trait;
use chrono_tz::Tz;
use pa_application::port::outbound::{
    BlockedCallLog, CalendarExtension, EventChanges, EventFields, EventWindow, ExtensionDescription,
    ExtensionError, ExtensionStorage, RemoteCalendar, RemoteEvent, StoreError,
};
use serde::{Deserialize, Serialize};

use super::egress::{Egress, GuardedClient};

pub use ics::{IcsEvent, Occurrence, named_occurrences, occurrences, parse_ics};

/// Reads the text at an address. A failure carries no part of the address.
#[async_trait]
pub trait Fetch: Send + Sync {
    async fn get(&self, url: &str) -> Result<String, String>;
}

/// A GET that returns the body of a 200 answer. It reaches only the origin of `address`, and redirects are not
/// followed. The reply waits for a read, so the timeouts are short.
pub struct HttpGet {
    client: GuardedClient,
}

impl HttpGet {
    pub fn new(address: &str, blocked: Arc<dyn BlockedCallLog>) -> Result<Self, String> {
        let client = Egress::allowing([address], blocked)
            .client(|builder| {
                builder.connect_timeout(StdDuration::from_secs(5)).timeout(StdDuration::from_secs(15))
            })
            .map_err(|_| "could not build the HTTP client".to_string())?;
        Ok(Self { client })
    }
}

#[async_trait]
impl Fetch for HttpGet {
    async fn get(&self, url: &str) -> Result<String, String> {
        let response = self
            .client
            .get(url)
            .map_err(|_| "blocked".to_string())?
            .header("Accept", "text/calendar")
            .send()
            .await
            .map_err(|e| if e.is_timeout() { "timed out" } else { "failed" }.to_string())?;
        if response.status().as_u16() != 200 {
            return Err(format!("status {}", response.status().as_u16()));
        }
        response.text().await.map_err(|_| "unreadable body".to_string())
    }
}

/// A GET over a client built for the origin of each address it is given, so no read reaches another host.
pub struct GuardedGet {
    blocked: Arc<dyn BlockedCallLog>,
}

impl GuardedGet {
    pub fn new(blocked: Arc<dyn BlockedCallLog>) -> Self {
        Self { blocked }
    }
}

#[async_trait]
impl Fetch for GuardedGet {
    async fn get(&self, url: &str) -> Result<String, String> {
        HttpGet::new(url, self.blocked.clone())?.get(url).await
    }
}

#[derive(Debug, thiserror::Error)]
#[error("a calendar address must be an https address")]
pub struct NotHttps;

/// Whether `address` is an https address with a host. The error does not name it.
pub fn check_address(address: &str) -> Result<(), NotHttps> {
    let parsed = reqwest::Url::parse(address.trim()).map_err(|_| NotHttps)?;
    if parsed.scheme() != "https" || parsed.host_str().is_none_or(str::is_empty) {
        return Err(NotHttps);
    }
    Ok(())
}

/// The Extension's id: what a Linked Calendar stores.
pub const ID: &str = "ics";

/// The key under which the Extension's storage holds its calendars, a JSON list of `IcsEntry`. Every value in the
/// storage is secret (ADR 0051), as the addresses are.
pub const CALENDARS_KEY: &str = "calendars";

pub fn description() -> ExtensionDescription {
    ExtensionDescription { id: ID.into(), name: "ICS address".into(), no_credential: false, shared: false }
}

/// One calendar of the Extension: its id, its name and its secret address. No Debug: it would print the address.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IcsEntry {
    pub id: String,
    pub name: String,
    pub address: String,
}

/// The calendars in `storage`; none when nothing is stored.
pub fn entries(storage: &ExtensionStorage) -> Result<Vec<IcsEntry>, StoreError> {
    let Some(text) = storage.get(CALENDARS_KEY)? else { return Ok(Vec::new()) };
    serde_json::from_str(&text).map_err(|_| StoreError("the ICS calendars could not be read".into()))
}

pub fn save_entries(storage: &ExtensionStorage, entries: &[IcsEntry]) -> Result<(), StoreError> {
    let text = serde_json::to_string(entries)
        .map_err(|_| StoreError("the ICS calendars could not be written".into()))?;
    storage.set(CALENDARS_KEY, &text)
}

/// The address of ADR 0023, from `CALENDAR_ICS_URL`, becomes the calendar "Calendar" the first time the backend
/// starts with this Extension (ADR 0077). Once the storage holds a list, also an empty one, the variable is not read
/// again, so a calendar the user removed does not come back.
pub fn adopt_address(storage: &ExtensionStorage, address: &str) -> Result<(), StoreError> {
    let address = address.trim();
    if address.is_empty() || storage.get(CALENDARS_KEY)?.is_some() {
        return Ok(());
    }
    if check_address(address).is_err() {
        tracing::warn!("CALENDAR_ICS_URL is not an https address and is left out");
        return Ok(());
    }
    save_entries(
        storage,
        &[IcsEntry { id: "calendar".into(), name: "Calendar".into(), address: address.into() }],
    )
}

/// The ICS Extension. It reads its calendars from its storage on each call, so a calendar the user adds counts at the
/// next Sync.
pub struct IcsExtension {
    storage: ExtensionStorage,
    zone: Tz,
    fetch: Arc<dyn Fetch>,
}

impl IcsExtension {
    pub fn new(storage: ExtensionStorage, zone: Tz, fetch: Arc<dyn Fetch>) -> Self {
        Self { storage, zone, fetch }
    }

    fn entries(&self) -> Result<Vec<IcsEntry>, ExtensionError> {
        entries(&self.storage).map_err(|e| ExtensionError(e.0))
    }
}

#[async_trait]
impl CalendarExtension for IcsExtension {
    async fn calendars(&self) -> Result<Vec<RemoteCalendar>, ExtensionError> {
        Ok(self
            .entries()?
            .into_iter()
            .map(|entry| RemoteCalendar { id: entry.id, name: entry.name, colour: None, writable: false })
            .collect())
    }

    /// Everything in the window on every read: an address has no change history.
    async fn changes(
        &self,
        calendar: &str,
        _: Option<&str>,
        window: EventWindow,
    ) -> Result<EventChanges, ExtensionError> {
        let entry = self
            .entries()?
            .into_iter()
            .find(|entry| entry.id == calendar)
            .ok_or_else(|| ExtensionError("no such calendar".into()))?;
        check_address(&entry.address).map_err(|e| ExtensionError(e.to_string()))?;
        let started = std::time::Instant::now();
        let parsed =
            self.fetch.get(&entry.address).await.and_then(|text| parse_ics(&text)).map_err(|cause| {
                tracing::warn!(took_ms = started.elapsed().as_millis() as u64, cause, "calendar read failed");
                ExtensionError(cause)
            })?;
        let mut taken: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        let events: Vec<RemoteEvent> = named_occurrences(&parsed, window.from, window.until, self.zone)
            .into_iter()
            .map(|occurrence| {
                let event = occurrence.event;
                // The UID and start name an occurrence; a text without UIDs falls back to the title.
                let base = format!(
                    "{}@{}",
                    occurrence.uid.unwrap_or_else(|| event.title.clone()),
                    event.start.timestamp()
                );
                let seen = taken.entry(base.clone()).or_default();
                *seen += 1;
                let id = if *seen == 1 { base } else { format!("{base}#{seen}") };
                RemoteEvent {
                    id,
                    title: event.title,
                    start: event.start,
                    end: event.end,
                    all_day: event.all_day,
                    location: event.location,
                    notes: String::new(),
                    series: occurrence.series,
                    original_start: occurrence.original_start,
                    version: None,
                    attendees: Vec::new(),
                }
            })
            .collect();
        tracing::debug!(
            events = events.len(),
            took_ms = started.elapsed().as_millis() as u64,
            "calendar read"
        );
        Ok(EventChanges { events, removed: Vec::new(), point: None, everything: true })
    }

    async fn create(&self, _: &str, _: &EventFields, _: &str) -> Result<RemoteEvent, ExtensionError> {
        Err(ExtensionError::read_only())
    }

    async fn change(
        &self,
        _: &str,
        _: &str,
        _: &EventFields,
        _: Option<&str>,
        _: &str,
    ) -> Result<Option<RemoteEvent>, ExtensionError> {
        Err(ExtensionError::read_only())
    }

    async fn delete(&self, _: &str, _: &str, _: Option<&str>, _: &str) -> Result<(), ExtensionError> {
        Err(ExtensionError::read_only())
    }
}
