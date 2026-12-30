use std::time::{Duration, Instant};

use serde_json::Value;
use tokio::sync::Mutex;

use crate::Failure;
use crate::config::ConnectorConfig;
use crate::http::HttpTransport;

const DEFAULT_LIFETIME: Duration = Duration::from_secs(300);
const EXPIRY_MARGIN: Duration = Duration::from_secs(60);

pub type Clock = Box<dyn Fn() -> Instant + Send + Sync>;

/// Exchanges the refresh token for an access token and keeps the access token in memory until a minute before it
/// expires.
pub struct AccessTokenSource {
    config: ConnectorConfig,
    http: HttpTransport,
    clock: Clock,
    cached: Mutex<Option<(String, Instant)>>,
}

impl AccessTokenSource {
    pub fn new(config: ConnectorConfig, http: HttpTransport) -> Self {
        Self::with_clock(config, http, Box::new(Instant::now))
    }

    pub fn with_clock(config: ConnectorConfig, http: HttpTransport, clock: Clock) -> Self {
        Self { config, http, clock, cached: Mutex::new(None) }
    }

    pub async fn current(&self) -> Result<String, Failure> {
        let mut cached = self.cached.lock().await;
        if let Some((token, expires_at)) = cached.as_ref()
            && (self.clock)() < *expires_at
        {
            return Ok(token.clone());
        }
        let form = [
            ("grant_type", "refresh_token"),
            ("refresh_token", self.config.refresh_token.as_str()),
            ("client_id", self.config.client_id.as_str()),
            ("client_secret", self.config.client_secret.as_str()),
        ];
        let response = self.http.post_form(&self.config.token_url(), &form).await?;
        if response.status != 200 {
            let refused = serde_json::from_str::<Value>(&response.body)
                .is_ok_and(|json| json.get("error").and_then(Value::as_str) == Some("invalid_grant"));
            return Err(if refused { Failure::SignInRefused } else { Failure::Unusable });
        }
        let json: Value = serde_json::from_str(&response.body).map_err(|_| Failure::Unusable)?;
        let token = json.get("access_token").and_then(Value::as_str).ok_or(Failure::Unusable)?.to_string();
        let lifetime = match json.get("expires_in") {
            None | Some(Value::Null) => DEFAULT_LIFETIME,
            Some(seconds) => Duration::from_secs(seconds.as_u64().ok_or(Failure::Unusable)?),
        };
        let expires_at = (self.clock)() + lifetime.saturating_sub(EXPIRY_MARGIN);
        *cached = Some((token.clone(), expires_at));
        Ok(token)
    }
}
