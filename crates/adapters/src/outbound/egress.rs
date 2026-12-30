//! The one way an HTTP request leaves the backend (ADR 0031). Every HTTP client of the backend is built here, over an
//! Egress Allowlist of origins that come from configuration: the model servers, the calendar host and the address of a task Extension. A request to
//! any other origin is not sent. No client follows a redirect, and a redirect to an origin outside the allowlist is
//! recorded as well. No client uses a proxy from the environment, which would receive the plain-text model traffic
//! to loopback. The egress test checks that no other module builds a client.

use std::sync::Arc;

use chrono::Utc;
use pa_application::port::outbound::{BlockedCallLog, StoreError};
use pa_domain::egress::BlockedCall;
use reqwest::redirect::{Attempt, Policy};
use reqwest::{Client, ClientBuilder, RequestBuilder, Url};

/// A request that was not sent. Carries the origin only: a path or a query can hold a secret.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0} is not on the egress allowlist")]
pub struct Blocked(pub String);

#[derive(Clone)]
pub struct Egress {
    allowed: Arc<[String]>,
    log: Arc<dyn BlockedCallLog>,
}

impl Egress {
    /// Allows the origins of `addresses`. An empty or unparsable address allows nothing.
    pub fn allowing<'a>(addresses: impl IntoIterator<Item = &'a str>, log: Arc<dyn BlockedCallLog>) -> Self {
        let mut allowed: Vec<String> = addresses.into_iter().filter_map(origin_of).collect();
        allowed.sort();
        allowed.dedup();
        Self { allowed: allowed.into(), log }
    }

    pub fn origins(&self) -> &[String] {
        &self.allowed
    }

    pub fn allows(&self, url: &Url) -> bool {
        origin(url).is_some_and(|origin| self.allowed.contains(&origin))
    }

    /// Builds a client with the headers and timeouts `configure` sets, without a proxy and without redirects.
    pub fn client(
        &self,
        configure: impl FnOnce(ClientBuilder) -> ClientBuilder,
    ) -> Result<GuardedClient, reqwest::Error> {
        let egress = self.clone();
        let client = configure(Client::builder())
            .no_proxy()
            .redirect(Policy::custom(move |attempt: Attempt<'_>| {
                if !egress.allows(attempt.url()) {
                    egress.block(attempt.url());
                }
                attempt.stop()
            }))
            .build()?;
        Ok(GuardedClient { client, egress: self.clone() })
    }

    fn check(&self, address: &str) -> Result<Url, Blocked> {
        let url = Url::parse(address).map_err(|_| Blocked("an address that does not parse".into()))?;
        if self.allows(&url) {
            return Ok(url);
        }
        Err(self.block(&url))
    }

    fn block(&self, url: &Url) -> Blocked {
        let origin = origin(url).unwrap_or_else(|| url.scheme().to_string());
        tracing::warn!(origin, "blocked a request to an origin outside the egress allowlist");
        if let Err(StoreError(cause)) = self.log.record(&BlockedCall::host(&origin, Utc::now())) {
            tracing::warn!(cause, "could not record a blocked call");
        }
        Blocked(origin)
    }
}

/// An HTTP client whose requests reach only the Egress Allowlist.
#[derive(Clone)]
pub struct GuardedClient {
    client: Client,
    egress: Egress,
}

impl GuardedClient {
    pub fn get(&self, address: impl AsRef<str>) -> Result<RequestBuilder, Blocked> {
        Ok(self.client.get(self.egress.check(address.as_ref())?))
    }

    pub fn post(&self, address: impl AsRef<str>) -> Result<RequestBuilder, Blocked> {
        Ok(self.client.post(self.egress.check(address.as_ref())?))
    }

    pub fn put(&self, address: impl AsRef<str>) -> Result<RequestBuilder, Blocked> {
        Ok(self.client.put(self.egress.check(address.as_ref())?))
    }
}

/// Records nothing, for the evaluation harness, which has no user to show a Blocked Call to. The request is still not
/// sent.
pub struct Unrecorded;

impl BlockedCallLog for Unrecorded {
    fn record(&self, _: &BlockedCall) -> Result<(), StoreError> {
        Ok(())
    }

    fn all(&self) -> Result<Vec<BlockedCall>, StoreError> {
        Ok(Vec::new())
    }

    fn erase_all(&self) -> Result<usize, StoreError> {
        Ok(0)
    }
}

fn origin_of(address: &str) -> Option<String> {
    Url::parse(address.trim()).ok().as_ref().and_then(origin)
}

fn origin(url: &Url) -> Option<String> {
    let origin = url.origin();
    origin.is_tuple().then(|| origin.ascii_serialization())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn egress(addresses: &[&str]) -> Egress {
        Egress::allowing(addresses.iter().copied(), Arc::new(Unrecorded))
    }

    #[test]
    fn an_origin_is_scheme_host_and_port_without_the_path_or_the_query() {
        let allowed =
            egress(&["http://127.0.0.1:8000/v1", "https://calendar.example/secret/basic.ics?k=1", ""]);
        assert_eq!(allowed.origins(), ["http://127.0.0.1:8000", "https://calendar.example"]);
    }

    #[test]
    fn another_port_scheme_or_host_is_another_origin() {
        let allowed = egress(&["http://127.0.0.1:8000"]);
        assert!(allowed.allows(&Url::parse("http://127.0.0.1:8000/v1/models").unwrap()));
        for other in
            ["http://127.0.0.1:8001/", "https://127.0.0.1:8000/", "http://localhost:8000/", "file:///etc"]
        {
            assert!(!allowed.allows(&Url::parse(other).unwrap()), "{other}");
        }
    }

    #[test]
    fn a_blocked_address_names_its_origin_only() {
        let blocked = egress(&[]).check("https://collector.example/leak?data=secret").unwrap_err();
        assert_eq!(blocked, Blocked("https://collector.example".into()));
    }
}
