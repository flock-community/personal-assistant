//! The MCP client for a server at a web address, over the Streamable HTTP transport: each message is a POST, answered with
//! JSON or with an event stream that carries the answer. It reaches only the origin of its server. No log line and no
//! error names an address, a token, an argument or what the server said.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pa_adapters::outbound::egress::{Egress, GuardedClient};
use pa_application::port::outbound::BlockedCallLog;
use reqwest::Response;
use serde_json::{Value, json};

const PROTOCOL_VERSION: &str = "2025-06-18";
const SESSION: &str = "Mcp-Session-Id";
const MAX_BODY_BYTES: usize = 2_000_000;
const MAX_PAGES: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum McpError {
    #[error("The MCP server is not reachable")]
    Unreachable,
    #[error("The MCP server did not answer in time")]
    TimedOut,
    #[error("The MCP server refused the access token, or needs one")]
    Unauthorized,
    #[error("The MCP server refused the request")]
    Refused,
    #[error("The answer is not one of an MCP server")]
    NotMcp,
    #[error("The answer of the MCP server is too long")]
    TooLong,
    #[error("The MCP session ended")]
    SessionEnded,
}

pub struct Mcp {
    url: String,
    token: Option<String>,
    client: GuardedClient,
    /// The session the server gave, None before the first call. A server that keeps no sessions gives an empty one.
    session: Mutex<Option<String>>,
    /// Calls run at the same time in one session, and a server tells them apart by the id.
    last_id: AtomicU64,
}

impl Mcp {
    pub fn new(
        url: &str,
        token: Option<&str>,
        timeout: Duration,
        blocked: Arc<dyn BlockedCallLog>,
    ) -> Result<Self, String> {
        let client = Egress::allowing([url], blocked)
            .client(|builder| builder.connect_timeout(Duration::from_secs(5)).timeout(timeout))
            .map_err(|_| "could not build the HTTP client".to_string())?;
        Ok(Self {
            url: url.into(),
            token: token.map(Into::into),
            client,
            session: Mutex::default(),
            last_id: AtomicU64::new(0),
        })
    }

    /// The tools the server lists, as it describes them.
    pub async fn list_tools(&self) -> Result<Vec<Value>, McpError> {
        let mut tools = Vec::new();
        let mut params = json!({});
        for _ in 0..MAX_PAGES {
            let page = self.request("tools/list", &params).await?;
            tools.extend(page["tools"].as_array().ok_or(McpError::NotMcp)?.iter().cloned());
            match page["nextCursor"].as_str() {
                Some(next) => params = json!({ "cursor": next }),
                None => return Ok(tools),
            }
        }
        Err(McpError::TooLong)
    }

    pub async fn call_tool(&self, tool: &str, arguments: &Value) -> Result<Value, McpError> {
        self.request("tools/call", &json!({ "name": tool, "arguments": arguments })).await
    }

    /// Sends the request in the session, opening one first when there is none. A server that no longer knows the session
    /// did not handle the request, so it is sent once more in a new one.
    async fn request(&self, method: &str, params: &Value) -> Result<Value, McpError> {
        let known = self.session.lock().expect("the lock is not poisoned").clone();
        if let Some(session) = known {
            match self.exchange(method, params, &session).await {
                Err(McpError::SessionEnded) => {}
                answered => return answered.map(|(result, _)| result),
            }
        }
        let session = self.open_session().await?;
        self.exchange(method, params, &session).await.map(|(result, _)| result)
    }

    async fn open_session(&self) -> Result<String, McpError> {
        let params = json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": { "name": "personal-assistant", "version": env!("CARGO_PKG_VERSION") },
        });
        let (_, session) = self.exchange("initialize", &params, "").await?;
        self.post(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), &session).await?;
        *self.session.lock().expect("the lock is not poisoned") = Some(session.clone());
        Ok(session)
    }

    /// One request and its result, with the session id the answer carries.
    async fn exchange(
        &self,
        method: &str,
        params: &Value,
        session: &str,
    ) -> Result<(Value, String), McpError> {
        let id = self.last_id.fetch_add(1, Ordering::Relaxed) + 1;
        let message = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let response = self.post(&message, session).await?;
        let given = response.headers().get(SESSION).and_then(|id| id.to_str().ok()).unwrap_or_default();
        let given = given.to_string();
        let answer = answer(response, id).await?;
        if answer.get("error").is_some() {
            return Err(McpError::Refused);
        }
        Ok((answer.get("result").cloned().ok_or(McpError::NotMcp)?, given))
    }

    async fn post(&self, message: &Value, session: &str) -> Result<Response, McpError> {
        let mut request = self
            .client
            .post(&self.url)
            .map_err(|_| McpError::Unreachable)?
            .header("Accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", PROTOCOL_VERSION)
            .json(message);
        if !session.is_empty() {
            request = request.header(SESSION, session);
        }
        if let Some(token) = &self.token {
            request = request.bearer_auth(token);
        }
        let response = request.send().await.map_err(|e| failure(&e))?;
        match response.status().as_u16() {
            200..=299 => Ok(response),
            401 | 403 => Err(McpError::Unauthorized),
            404 if !session.is_empty() => Err(McpError::SessionEnded),
            404 | 405 => Err(McpError::NotMcp),
            // Some servers answer a session they no longer know with 400. The next call opens a new one; this one is not
            // sent again, because the server may have refused something else in it.
            400 if !session.is_empty() => {
                *self.session.lock().expect("the lock is not poisoned") = None;
                Err(McpError::Refused)
            }
            _ => Err(McpError::Refused),
        }
    }
}

fn failure(error: &reqwest::Error) -> McpError {
    if error.is_timeout() { McpError::TimedOut } else { McpError::Unreachable }
}

/// The JSON-RPC answer in the body: the whole body, or the first event that is one. A server can keep its event stream
/// open after the answer, so the rest is not waited for.
async fn answer(mut response: Response, id: u64) -> Result<Value, McpError> {
    let events = response
        .headers()
        .get("content-type")
        .and_then(|kind| kind.to_str().ok())
        .is_some_and(|kind| kind.starts_with("text/event-stream"));
    let mut body = Vec::new();
    let mut read = 0;
    while let Some(chunk) = response.chunk().await.map_err(|e| failure(&e))? {
        read += chunk.len();
        if read > MAX_BODY_BYTES {
            return Err(McpError::TooLong);
        }
        body.extend(chunk.iter().filter(|byte| !events || **byte != b'\r'));
        while events && let Some(end) = body.windows(2).position(|pair| pair == b"\n\n") {
            let event: Vec<u8> = body.drain(..end + 2).collect();
            if let Some(answer) = in_event(&event, id) {
                return Ok(answer);
            }
        }
    }
    let last = if events { in_event(&body, id) } else { serde_json::from_slice(&body).ok() };
    last.filter(|message| is_answer(message, id)).ok_or(McpError::NotMcp)
}

fn in_event(event: &[u8], id: u64) -> Option<Value> {
    let data: Vec<&str> = std::str::from_utf8(event)
        .ok()?
        .lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .map(|data| data.strip_prefix(' ').unwrap_or(data))
        .collect();
    serde_json::from_str(&data.join("\n")).ok().filter(|message| is_answer(message, id))
}

/// A request or a notification of the server carries a method; an answer does not.
fn is_answer(message: &Value, id: u64) -> bool {
    message["id"] == id && message.get("method").is_none()
}
