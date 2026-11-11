//! The user's calendar from its secret ICS address (ADR 0023): one fixed GET that carries nothing from the
//! conversation. The address is a credential, so no log line and no error names it. Besides the model gateway, this
//! is the one adapter that reaches the network; its client reaches only the origin of the address (ADR 0031), over
//! HTTPS, and does not follow redirects.

mod ics;

use std::sync::Arc;
use std::time::Duration as StdDuration;

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use chrono_tz::Tz;
use pa_application::port::outbound::{BlockedCallLog, Calendar};
use pa_domain::calendar::CalendarEvent;
use tokio::sync::Mutex;

use super::egress::{Egress, GuardedClient};

pub use ics::{IcsEvent, occurrences, parse_ics};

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

#[derive(Debug, thiserror::Error)]
#[error("calendar.ics_url is not an https address")]
pub struct NotHttps;

struct Read {
    events: Option<Vec<IcsEvent>>,
    at: Option<DateTime<Utc>>,
}

/// A read is kept for `ttl`. A failed read keeps the events of the last read that worked, and is stamped like a
/// read that worked, so an unreachable calendar is tried once per `ttl`, not on every turn. An empty address
/// switches the calendar off: nothing is fetched.
pub struct IcsCalendar {
    address: Option<String>,
    zone: Tz,
    fetch: Arc<dyn Fetch>,
    ttl: Duration,
    read: Mutex<Read>,
}

impl IcsCalendar {
    pub fn new(url: &str, zone: Tz, fetch: Arc<dyn Fetch>) -> Result<Self, NotHttps> {
        let url = url.trim();
        let address = if url.is_empty() {
            None
        } else {
            let parsed = reqwest::Url::parse(url).map_err(|_| NotHttps)?;
            if parsed.scheme() != "https" || parsed.host_str().is_none_or(str::is_empty) {
                return Err(NotHttps);
            }
            Some(url.to_string())
        };
        Ok(Self {
            address,
            zone,
            fetch,
            ttl: Duration::minutes(5),
            read: Mutex::new(Read { events: None, at: None }),
        })
    }
}

#[async_trait]
impl Calendar for IcsCalendar {
    fn enabled(&self) -> bool {
        self.address.is_some()
    }

    async fn between(
        &self,
        now: DateTime<Utc>,
        from: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Option<Vec<CalendarEvent>> {
        let address = self.address.as_ref()?;
        let mut read = self.read.lock().await;
        if read.at.is_none_or(|at| now - at >= self.ttl) {
            let started = std::time::Instant::now();
            match self.fetch.get(address).await.and_then(|text| parse_ics(&text)) {
                Ok(events) => {
                    tracing::debug!(
                        events = events.len(),
                        took_ms = started.elapsed().as_millis() as u64,
                        "calendar read"
                    );
                    read.events = Some(events);
                }
                Err(cause) => tracing::warn!(
                    took_ms = started.elapsed().as_millis() as u64,
                    cause = cause.as_str(),
                    kept = read.events.is_some(),
                    "calendar read failed"
                ),
            }
            read.at = Some(now);
        }
        let events = read.events.as_ref()?;
        Some(occurrences(events, from, until, self.zone))
    }
}
