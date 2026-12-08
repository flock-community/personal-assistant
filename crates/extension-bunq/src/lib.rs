//! The Extension for bunq (ADR 0078): it reads the user's monetary accounts and their payments through the bunq API, and
//! nothing else. The contract for Transactions has no write, and this crate sends a POST only to register itself and
//! to open a session (`Registration`): it cannot make a payment, move money or change anything at bunq.
//!
//! bunq's own setup: the client makes an RSA key pair and sends its public key to make an installation, registers this
//! device with the user's API key, then opens a session. Each registration request is signed with the client's private
//! key. Every answer after the installation is signed by bunq, and an answer whose signature does not verify against
//! the key bunq gave at the installation is not used.
//!
//! The API key, the private key, the installation and the session are kept in the Extension's storage (ADR 0051). They
//! are credentials: no log line and no error names one, and the client reaches only the origin of the configured
//! address, over HTTPS (or loopback, for tests), without redirects (ADR 0031).

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use chrono::NaiveDate;
use pa_adapters::outbound::egress::{Egress, GuardedClient};
use pa_application::port::outbound::{
    BlockedCallLog, ExtensionDescription, ExtensionError, ExtensionStorage, MoneyExtension, RemoteBookings,
    RemoteMoneyAccount, TOKEN_KEY,
};
use pa_domain::money::{AccountKind, TransactionFields, currency_code, normalize_iban, parse_amount};
use rsa::pkcs1v15::{Signature, SigningKey, VerifyingKey};
use rsa::pkcs8::{DecodePrivateKey, DecodePublicKey, EncodePrivateKey, EncodePublicKey, LineEnding};
use rsa::sha2::Sha256;
use rsa::signature::{SignatureEncoding, Signer, Verifier};
use rsa::{RsaPrivateKey, RsaPublicKey};
use serde::Deserialize;
use serde_json::{Value, json};

const MAX_BODY_BYTES: usize = 20_000_000;

/// The most payments bunq returns in one page.
const PAGE_SIZE: usize = 200;

/// A read stops after this many pages of one account: 200 000 payments.
const MAX_PAGES: usize = 1000;

/// The size of the client's key pair.
const KEY_BITS: usize = 2048;

/// The keys of the Extension's storage. The API key is under `TOKEN_KEY`, as the contract asks (ADR 0051).
const PRIVATE_KEY: &str = "private_key";
const INSTALLATION_TOKEN: &str = "installation_token";
const SERVER_PUBLIC_KEY: &str = "server_public_key";
const DEVICE_REGISTERED: &str = "device_registered";
const SESSION_TOKEN: &str = "session_token";
const USER_ID: &str = "user_id";

/// How bunq describes itself to the core. The id is what a kept account's source stores.
pub fn description() -> ExtensionDescription {
    ExtensionDescription { id: "bunq".into(), name: "bunq".into() }
}

/// The configuration of the bunq Extension, the section `[connectors.bunq]`. The API key is not here: the user sets
/// it, and it is kept in the Extension's storage. bunq's sandbox is `https://public-api.sandbox.bunq.com`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct BunqConfig {
    pub url: String,
    /// The wait before each read, so a Sync stays under bunq's limit of three reads in three seconds.
    pub pause_ms: u64,
    /// Registers the device for any address (`permitted_ips: ["*"]`). Off, bunq binds it to the address of the
    /// registration, and a laptop on another network is refused. bunq accepts it only for an API key made for any
    /// address.
    pub any_address: bool,
}

impl Default for BunqConfig {
    fn default() -> Self {
        Self { url: "https://api.bunq.com".into(), pause_ms: 1100, any_address: false }
    }
}

/// The only requests this Extension sends that are not a read: the three steps that register it and open a session.
#[derive(Clone, Copy, Debug)]
enum Registration {
    Installation,
    Device,
    Session,
}

impl Registration {
    fn path(self) -> &'static str {
        match self {
            Self::Installation => "/v1/installation",
            Self::Device => "/v1/device-server",
            Self::Session => "/v1/session-server",
        }
    }
}

pub struct BunqExtension {
    client: GuardedClient,
    base: String,
    storage: ExtensionStorage,
    pause: Duration,
    page_size: usize,
    any_address: bool,
}

fn failure(text: &str) -> ExtensionError {
    ExtensionError(text.into())
}

fn storage_failed<E>(_: E) -> ExtensionError {
    failure("storage failed")
}

impl BunqExtension {
    /// `config.url` must be https, or http on a loopback host (for tests). The client reaches that origin only.
    pub fn new(
        config: &BunqConfig,
        storage: ExtensionStorage,
        blocked: Arc<dyn BlockedCallLog>,
    ) -> Result<Self, String> {
        let url = reqwest::Url::parse(&config.url).map_err(|_| "connectors.bunq.url is not an address")?;
        let loopback = url.host_str().is_some_and(|host| {
            host == "localhost"
                || host.trim_matches(['[', ']']).parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
        });
        if !(url.scheme() == "https" || url.scheme() == "http" && loopback) {
            return Err("connectors.bunq.url is not an https address".into());
        }
        let client = Egress::allowing([config.url.as_str()], blocked)
            .client(|builder| {
                builder.connect_timeout(Duration::from_secs(5)).timeout(Duration::from_secs(30))
            })
            .map_err(|_| "could not build the HTTP client".to_string())?;
        Ok(Self {
            client,
            base: config.url.trim_end_matches('/').into(),
            storage,
            pause: Duration::from_millis(config.pause_ms),
            page_size: PAGE_SIZE,
            any_address: config.any_address,
        })
    }

    /// A smaller page, for tests of the paging.
    pub fn with_page_size(mut self, page_size: usize) -> Self {
        self.page_size = page_size.clamp(1, PAGE_SIZE);
        self
    }

    fn stored(&self, key: &str) -> Result<Option<String>, ExtensionError> {
        self.storage.get(key).map_err(storage_failed)
    }

    fn api_key(&self) -> Result<String, ExtensionError> {
        // No API key stored is the same as one bunq refused.
        self.stored(TOKEN_KEY)?
            .filter(|k| !k.trim().is_empty())
            .ok_or_else(ExtensionError::credentials_refused)
    }

    /// The client's private key, made and stored on first use.
    async fn private_key(&self) -> Result<RsaPrivateKey, ExtensionError> {
        if let Some(pem) = self.stored(PRIVATE_KEY)? {
            return RsaPrivateKey::from_pkcs8_pem(&pem).map_err(|_| failure("stored key unreadable"));
        }
        let key = tokio::task::spawn_blocking(|| RsaPrivateKey::new(&mut rsa::rand_core::OsRng, KEY_BITS))
            .await
            .map_err(|_| failure("key generation failed"))?
            .map_err(|_| failure("key generation failed"))?;
        let pem = key.to_pkcs8_pem(LineEnding::LF).map_err(|_| failure("key generation failed"))?;
        self.storage.set(PRIVATE_KEY, &pem).map_err(storage_failed)?;
        Ok(key)
    }

    fn headers(request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        request
            .header("Cache-Control", "no-cache")
            .header("User-Agent", "personal-assistant")
            .header("X-Bunq-Language", "en_US")
            .header("X-Bunq-Region", "nl_NL")
            .header("X-Bunq-Geolocation", "0 0 0 0 000")
            .header("X-Bunq-Client-Request-Id", uuid::Uuid::new_v4().to_string())
    }

    /// The status, bunq's signature and the body of an answer. No error carries a credential or a body.
    async fn send(
        request: reqwest::RequestBuilder,
    ) -> Result<(u16, Option<String>, Vec<u8>), ExtensionError> {
        let mut response = request
            .send()
            .await
            .map_err(|e| failure(if e.is_timeout() { "timed out" } else { "not reached" }))?;
        let status = response.status().as_u16();
        let signature =
            response.headers().get("X-Bunq-Server-Signature").and_then(|v| v.to_str().ok()).map(String::from);
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| failure("unreadable body"))? {
            body.extend_from_slice(&chunk);
            if body.len() > MAX_BODY_BYTES {
                return Err(failure("body too long"));
            }
        }
        Ok((status, signature, body))
    }

    fn check_status(status: u16) -> Result<(), ExtensionError> {
        match status {
            200 => Ok(()),
            429 => Err(ExtensionError::slow_down()),
            401 | 403 => Err(ExtensionError::credentials_refused()),
            other => Err(ExtensionError(format!("status {other}"))),
        }
    }

    /// The answer's body, when bunq's signature over it verifies against the key bunq gave at the installation.
    fn verified(&self, signature: Option<&str>, body: &[u8]) -> Result<Value, ExtensionError> {
        let server_key = self.stored(SERVER_PUBLIC_KEY)?.ok_or_else(|| failure("no server key"))?;
        if !verify(&server_key, body, signature.unwrap_or_default()) {
            return Err(failure("the answer's signature does not verify"));
        }
        serde_json::from_slice(body).map_err(|_| failure("unreadable answer"))
    }

    /// One registration step, signed with the client's key.
    async fn register(
        &self,
        step: Registration,
        body: &Value,
        authentication: Option<&str>,
    ) -> Result<Value, ExtensionError> {
        let key = self.private_key().await?;
        let bytes = body.to_string();
        let mut request = Self::headers(
            self.client.post(format!("{}{}", self.base, step.path())).map_err(|_| failure("blocked"))?,
        )
        .header("Content-Type", "application/json")
        .header("X-Bunq-Client-Signature", sign(&key, bytes.as_bytes()));
        if let Some(token) = authentication {
            request = request.header("X-Bunq-Client-Authentication", token);
        }
        let (status, signature, answer) = Self::send(request.body(bytes)).await?;
        Self::check_status(status)?;
        match step {
            // The installation answer brings the key that the later answers are checked with.
            Registration::Installation => {
                serde_json::from_slice(&answer).map_err(|_| failure("unreadable answer"))
            }
            Registration::Device | Registration::Session => self.verified(signature.as_deref(), &answer),
        }
    }

    /// The session token and the user's id, registering and opening a session first where needed.
    async fn session(&self) -> Result<(String, String), ExtensionError> {
        let api_key = self.api_key()?;
        if let (Some(token), Some(user)) = (self.stored(SESSION_TOKEN)?, self.stored(USER_ID)?) {
            return Ok((token, user));
        }
        let installation = match (self.stored(INSTALLATION_TOKEN)?, self.stored(SERVER_PUBLIC_KEY)?) {
            (Some(token), Some(_)) => token,
            _ => {
                let key = self.private_key().await?;
                let public = key
                    .to_public_key()
                    .to_public_key_pem(LineEnding::LF)
                    .map_err(|_| failure("key unreadable"))?;
                let answer = self
                    .register(Registration::Installation, &json!({ "client_public_key": public }), None)
                    .await?;
                let token =
                    field(&answer, "Token", "token").ok_or_else(|| failure("no installation token"))?;
                let server = field(&answer, "ServerPublicKey", "server_public_key")
                    .ok_or_else(|| failure("no server key"))?;
                RsaPublicKey::from_public_key_pem(&server).map_err(|_| failure("server key unreadable"))?;
                self.storage.set(SERVER_PUBLIC_KEY, &server).map_err(storage_failed)?;
                self.storage.set(INSTALLATION_TOKEN, &token).map_err(storage_failed)?;
                self.storage.remove(DEVICE_REGISTERED).map_err(storage_failed)?;
                token
            }
        };
        if self.stored(DEVICE_REGISTERED)?.is_none() {
            // With no permitted IPs, bunq binds the device to the address this request comes from.
            let mut device = json!({ "description": "Personal Assistant", "secret": api_key });
            if self.any_address {
                device["permitted_ips"] = json!(["*"]);
            }
            self.register(Registration::Device, &device, Some(&installation)).await?;
            self.storage.set(DEVICE_REGISTERED, "yes").map_err(storage_failed)?;
        }
        let answer =
            self.register(Registration::Session, &json!({ "secret": api_key }), Some(&installation)).await?;
        let token = field(&answer, "Token", "token").ok_or_else(|| failure("no session token"))?;
        let user = user_id(&answer).ok_or_else(|| failure("no user"))?;
        self.storage.set(SESSION_TOKEN, &token).map_err(storage_failed)?;
        self.storage.set(USER_ID, &user).map_err(storage_failed)?;
        Ok((token, user))
    }

    /// One read under `/v1/user/{user}`. A session bunq no longer accepts is opened again once.
    async fn read(&self, path_under_user: &str) -> Result<Value, ExtensionError> {
        for attempt in 0..2 {
            let (token, user) = self.session().await?;
            tokio::time::sleep(self.pause).await;
            let request = Self::headers(
                self.client
                    .get(format!("{}/v1/user/{user}{path_under_user}", self.base))
                    .map_err(|_| failure("blocked"))?,
            )
            .header("X-Bunq-Client-Authentication", token);
            let (status, signature, body) = Self::send(request).await?;
            if status == 401 && attempt == 0 {
                self.storage.remove(SESSION_TOKEN).map_err(storage_failed)?;
                self.storage.remove(USER_ID).map_err(storage_failed)?;
                continue;
            }
            Self::check_status(status)?;
            return self.verified(signature.as_deref(), &body);
        }
        Err(ExtensionError::credentials_refused())
    }
}

#[async_trait]
impl MoneyExtension for BunqExtension {
    async fn accounts(&self) -> Result<Vec<RemoteMoneyAccount>, ExtensionError> {
        let answer = self.read(&format!("/monetary-account?count={PAGE_SIZE}")).await?;
        Ok(items(&answer).iter().filter_map(account).collect())
    }

    async fn bookings(
        &self,
        account: &str,
        since: Option<&str>,
        from: NaiveDate,
    ) -> Result<RemoteBookings, ExtensionError> {
        if account.is_empty() || !account.chars().all(|c| c.is_ascii_digit()) {
            return Err(failure("not a bunq account id"));
        }
        let since: Option<u64> =
            since.map(|s| s.parse().map_err(|_| failure("not a bunq point"))).transpose()?;
        let mut collected = Vec::new();
        let mut older_than: Option<u64> = None;
        'pages: for _ in 0..MAX_PAGES {
            let mut path = format!("/monetary-account/{account}/payment?count={}", self.page_size);
            if let Some(older) = older_than {
                path.push_str(&format!("&older_id={older}"));
            }
            let answer = self.read(&path).await?;
            let payments: Vec<(u64, TransactionFields)> = items(&answer).iter().filter_map(payment).collect();
            if payments.is_empty() {
                break;
            }
            // bunq answers newest first.
            for (id, fields) in &payments {
                let done = match since {
                    Some(point) => *id <= point,
                    None => fields.booked < from,
                };
                if done {
                    break 'pages;
                }
                collected.push((*id, fields.clone()));
            }
            let oldest = payments.iter().map(|(id, _)| *id).min();
            if payments.len() < self.page_size || oldest == older_than {
                break;
            }
            older_than = oldest;
        }
        let point = collected.iter().map(|(id, _)| *id).max().or(since).map(|id| id.to_string());
        collected.sort_by_key(|(id, _)| *id);
        Ok(RemoteBookings { bookings: collected.into_iter().map(|(_, fields)| fields).collect(), point })
    }

    fn forget(&self) -> Result<(), pa_application::port::outbound::StoreError> {
        for key in
            [PRIVATE_KEY, INSTALLATION_TOKEN, SERVER_PUBLIC_KEY, DEVICE_REGISTERED, SESSION_TOKEN, USER_ID]
        {
            self.storage.remove(key)?;
        }
        Ok(())
    }
}

fn sign(key: &RsaPrivateKey, body: &[u8]) -> String {
    let signature: Signature = SigningKey::<Sha256>::new(key.clone()).sign(body);
    BASE64.encode(signature.to_bytes())
}

fn verify(server_key_pem: &str, body: &[u8], signature: &str) -> bool {
    let Ok(key) = RsaPublicKey::from_public_key_pem(server_key_pem) else { return false };
    let Ok(bytes) = BASE64.decode(signature.trim()) else { return false };
    let Ok(signature) = Signature::try_from(bytes.as_slice()) else { return false };
    VerifyingKey::<Sha256>::new(key).verify(body, &signature).is_ok()
}

/// The objects of an answer's `Response` list.
fn items(answer: &Value) -> &[Value] {
    answer.get("Response").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

/// The text of `name` in the first item that holds an object under `kind`.
fn field(answer: &Value, kind: &str, name: &str) -> Option<String> {
    items(answer).iter().find_map(|item| item.get(kind)?.get(name)?.as_str().map(String::from))
}

/// The id of the user a session belongs to: `UserPerson`, `UserCompany` or `UserApiKey`.
fn user_id(answer: &Value) -> Option<String> {
    items(answer).iter().find_map(|item| {
        let (kind, inner) = item.as_object()?.iter().next()?;
        kind.starts_with("User").then(|| inner.get("id")?.as_u64().map(|id| id.to_string()))?
    })
}

fn money(value: &Value) -> Option<(i64, String)> {
    Some((parse_amount(value.get("value")?.as_str()?)?, currency_code(value.get("currency")?.as_str()?)?))
}

/// A monetary account of any kind: `MonetaryAccountBank`, `MonetaryAccountSavings`, `MonetaryAccountJoint` and others.
fn account(item: &Value) -> Option<RemoteMoneyAccount> {
    let (kind, inner) = item.as_object()?.iter().next()?;
    let id = inner.get("id")?.as_u64()?;
    let iban = inner.get("alias")?.as_array().and_then(|aliases| {
        aliases.iter().find(|a| a.get("type").and_then(Value::as_str) == Some("IBAN"))?.get("value")?.as_str()
    });
    let balance = inner.get("balance").and_then(money);
    Some(RemoteMoneyAccount {
        id: id.to_string(),
        name: inner.get("description").and_then(Value::as_str).unwrap_or("bunq").to_string(),
        kind: if kind.contains("Savings") { AccountKind::Savings } else { AccountKind::Checking },
        currency: inner
            .get("currency")
            .and_then(Value::as_str)
            .and_then(currency_code)
            .or_else(|| balance.as_ref().map(|(_, c)| c.clone()))?,
        iban: iban.map(normalize_iban),
        balance_cents: balance.map(|(cents, _)| cents),
        active: inner.get("status").and_then(Value::as_str) == Some("ACTIVE"),
    })
}

/// A `Payment`, with its id. Its day is the day of `created` as bunq writes it.
fn payment(item: &Value) -> Option<(u64, TransactionFields)> {
    let inner = item.get("Payment")?;
    let id = inner.get("id")?.as_u64()?;
    let booked: NaiveDate = inner.get("created")?.as_str()?.get(..10)?.parse().ok()?;
    let (amount_cents, currency) = money(inner.get("amount")?)?;
    let counterparty = inner.get("counterparty_alias");
    Some((
        id,
        TransactionFields {
            booked,
            value_date: None,
            amount_cents,
            currency,
            counterparty_name: text(counterparty.and_then(|c| c.get("display_name"))).map(String::from),
            counterparty_iban: text(counterparty.and_then(|c| c.get("iban"))).map(normalize_iban),
            description: text(inner.get("description")).unwrap_or_default().to_string(),
            kind: text(inner.get("type")).map(String::from),
            balance_after_cents: inner.get("balance_after_mutation").and_then(money).map(|(cents, _)| cents),
            bank_reference: Some(id.to_string()),
        },
    ))
}

fn text(value: Option<&Value>) -> Option<&str> {
    value.and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    /// ADR 0078: apart from the registration steps, the Extension sends only GET requests. The client it is given
    /// offers `get` and `post` and nothing else; this checks that `post` is called in one place, the one that takes a
    /// `Registration`.
    #[test]
    fn the_only_request_that_is_not_a_read_is_a_registration_step() {
        let source = include_str!("lib.rs");
        let code = &source[..source.find("#[cfg(test)]").unwrap()];
        let post = concat!(".po", "st(");
        assert_eq!(code.matches(post).count(), 1);
        let at = code.find(post).unwrap();
        let function = &code[code[..at].rfind("async fn ").unwrap()..at];
        assert!(function.starts_with("async fn register(") && function.contains("step: Registration"));
        for verb in [".put(", ".patch(", ".delete(", ".request("] {
            assert!(!code.contains(verb), "{verb}");
        }
    }
}
