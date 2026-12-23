//! The one-time OAuth consent flow for an installed app: a loopback redirect on an ephemeral port, with PKCE. It
//! writes no files; it hands the refresh token back to whoever started it: the backend (ADR 0088) or the
//! `gmail-consent` program.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

use crate::config::ConnectorConfig;
use crate::http::HttpTransport;

/// Opened by the user's browser. The process itself never contacts this host.
pub const AUTHORIZATION_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
/// gmail.modify can also send mail and delete it. The tool allow-list of the server is what keeps the Connector to
/// labels.
pub const SCOPE: &str = "https://www.googleapis.com/auth/gmail.modify";
const TIMEOUT: Duration = Duration::from_secs(5 * 60);
const MAX_REQUEST_BYTES: usize = 16 * 1024;

type Outcome = Result<String, String>;

pub struct Consent {
    config: ConnectorConfig,
    http: HttpTransport,
    authorization_url: String,
}

impl Consent {
    pub fn new(config: ConnectorConfig, http: HttpTransport) -> Self {
        Self::with_authorization_url(config, http, AUTHORIZATION_URL)
    }

    pub fn with_authorization_url(
        config: ConnectorConfig,
        http: HttpTransport,
        authorization_url: &str,
    ) -> Self {
        Self { config, http, authorization_url: authorization_url.to_string() }
    }

    /// `announce` receives the URL the user opens in a browser. Returns the refresh token. A redirect with a missing
    /// or wrong state is answered 400 and ignored; a refusal with the right state ends the flow.
    pub async fn run(&self, announce: impl AsyncFnOnce(String)) -> Result<String, String> {
        let verifier = random_url_safe(64);
        let state = random_url_safe(16);
        let listener =
            TcpListener::bind(("127.0.0.1", 0)).await.map_err(|_| "could not listen on loopback")?;
        let redirect_uri =
            format!("http://127.0.0.1:{}", listener.local_addr().map_err(|e| e.to_string())?.port());
        let (sender, receiver) = oneshot::channel::<Outcome>();
        let redirects = tokio::spawn(receive_redirects(listener, state.clone(), sender));

        announce(self.authorization_request_url(&redirect_uri, &state, &challenge(&verifier))).await;
        let outcome = tokio::time::timeout(TIMEOUT, receiver).await;
        redirects.abort();
        let code = match outcome {
            Ok(Ok(code)) => code?,
            Ok(Err(_)) => return Err("the redirect listener stopped".into()),
            Err(_) => return Err("no redirect came within 5 minutes".into()),
        };
        self.exchange_for_refresh_token(&code, &verifier, &redirect_uri).await
    }

    fn authorization_request_url(&self, redirect_uri: &str, state: &str, challenge: &str) -> String {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs([
                ("client_id", self.config.client_id.as_str()),
                ("redirect_uri", redirect_uri),
                ("response_type", "code"),
                ("scope", SCOPE),
                ("state", state),
                ("code_challenge", challenge),
                ("code_challenge_method", "S256"),
                ("access_type", "offline"),
                ("prompt", "consent"),
            ])
            .finish();
        format!("{}?{query}", self.authorization_url)
    }

    async fn exchange_for_refresh_token(&self, code: &str, verifier: &str, redirect_uri: &str) -> Outcome {
        let form = [
            ("grant_type", "authorization_code"),
            ("code", code),
            ("code_verifier", verifier),
            ("redirect_uri", redirect_uri),
            ("client_id", self.config.client_id.as_str()),
            ("client_secret", self.config.client_secret.as_str()),
        ];
        let response =
            self.http.post_form(&self.config.token_url(), &form).await.map_err(|f| f.to_string())?;
        if response.status != 200 {
            return Err(format!("token endpoint answered HTTP {}", response.status));
        }
        serde_json::from_str::<Value>(&response.body)
            .ok()
            .and_then(|json| json.get("refresh_token").and_then(Value::as_str).map(str::to_string))
            .ok_or_else(|| {
                "no refresh token came back; revoke the app at myaccount.google.com/permissions and try again"
                    .to_string()
            })
    }
}

/// The PKCE S256 challenge of `verifier`.
pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn random_url_safe(bytes: usize) -> String {
    let mut random = vec![0u8; bytes];
    getrandom::fill(&mut random).expect("the system has a random source");
    URL_SAFE_NO_PAD.encode(random)
}

async fn receive_redirects(listener: TcpListener, state: String, sender: oneshot::Sender<Outcome>) {
    let sender = Arc::new(Mutex::new(Some(sender)));
    while let Ok((mut connection, _)) = listener.accept().await {
        let state = state.clone();
        let sender = sender.clone();
        tokio::spawn(async move {
            let Some(target) = read_request_target(&mut connection).await else { return };
            let (status, message) = handle(&target, &state, &sender);
            let reason = if status == 200 { "OK" } else { "Bad Request" };
            let response = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{message}",
                message.len()
            );
            let _ = connection.write_all(response.as_bytes()).await;
            let _ = connection.shutdown().await;
        });
    }
}

fn handle(
    target: &str,
    state: &str,
    sender: &Mutex<Option<oneshot::Sender<Outcome>>>,
) -> (u16, &'static str) {
    let params = target.split_once('?').map_or(Some(Vec::new()), |(_, query)| parse_query(query));
    let Some(params) = params else { return (400, "Unexpected request.") };
    let param = |name: &str| params.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str());
    if param("state") != Some(state) {
        return (400, "Unexpected request.");
    }
    let mut sender = sender.lock().expect("the lock is not poisoned");
    if sender.is_none() {
        return (400, "Consent was already handled.");
    }
    if param("error").is_some() {
        let _ = sender.take().expect("checked above").send(Err("consent was refused".into()));
        return (400, "Consent was refused. You can close this tab.");
    }
    match param("code") {
        Some(code) => {
            let _ = sender.take().expect("checked above").send(Ok(code.to_string()));
            (200, "Consent received. You can close this tab.")
        }
        None => (400, "Unexpected request."),
    }
}

/// The request target of the request line, read from at most [`MAX_REQUEST_BYTES`] of the head.
async fn read_request_target(connection: &mut (impl AsyncReadExt + Unpin)) -> Option<String> {
    let mut head = Vec::new();
    let mut chunk = [0u8; 1024];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") && head.len() < MAX_REQUEST_BYTES {
        let read = connection.read(&mut chunk).await.ok()?;
        if read == 0 {
            break;
        }
        head.extend_from_slice(&chunk[..read]);
    }
    let head = String::from_utf8_lossy(&head);
    let line = head.lines().next()?;
    let mut parts = line.split(' ');
    parts.next()?;
    parts.next().map(str::to_string)
}

/// Pairs of a query string, decoded as a form. None on a malformed percent escape.
fn parse_query(query: &str) -> Option<Vec<(String, String)>> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(key, value)| Some((key.to_string(), decode_component(value)?)))
        .collect()
}

fn decode_component(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => decoded.push(b' '),
            b'%' => {
                let hex = bytes.get(i + 1..i + 3).filter(|h| h.iter().all(u8::is_ascii_hexdigit))?;
                decoded.push(u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?);
                i += 2;
            }
            byte => decoded.push(byte),
        }
        i += 1;
    }
    String::from_utf8(decoded).ok()
}
