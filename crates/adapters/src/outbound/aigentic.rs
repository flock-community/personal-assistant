use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use super::egress::{Egress, GuardedClient, Unrecorded};

/// Why a run was not published. Names a status or a cause, never a body or the secret.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("Aigentic platform: {0}")]
pub struct PublishError(String);

/// The gateway of an Aigentic platform, which takes the finished runs of one agent. Only the evaluation harness uses
/// it, for invented cases; the backend never builds one (ADR 0087).
pub struct AigenticGateway {
    client: GuardedClient,
    runs: String,
    agent: String,
    secret: String,
}

impl AigenticGateway {
    /// Plain http is refused outside this machine, because Basic authentication carries the secret in clear text.
    pub fn new(base_url: &str, agent: &str, secret: &str) -> Result<Self, PublishError> {
        let base = reqwest::Url::parse(base_url.trim())
            .map_err(|_| PublishError("the address does not parse".into()))?;
        let loopback = matches!(base.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        if base.scheme() != "https" && !(base.scheme() == "http" && loopback) {
            return Err(PublishError("the address must be https, or http on this machine".into()));
        }
        let runs = format!("{}/gateway/runs", base.as_str().trim_end_matches('/'));
        let client = Egress::allowing([runs.as_str()], Arc::new(Unrecorded))
            .client(|builder| {
                builder.connect_timeout(Duration::from_secs(5)).timeout(Duration::from_secs(30))
            })
            .map_err(|_| PublishError("could not build the HTTP client".into()))?;
        Ok(Self { client, runs, agent: agent.into(), secret: secret.into() })
    }

    /// Publishes one `RunDto` and returns the id the platform gave the run.
    pub async fn publish(&self, run: &Value) -> Result<String, PublishError> {
        let response = self
            .client
            .post(&self.runs)
            .map_err(|e| PublishError(e.to_string()))?
            .basic_auth(&self.agent, Some(&self.secret))
            .json(run)
            .send()
            .await
            .map_err(|_| PublishError("did not answer".into()))?;
        let status = response.status().as_u16();
        if status != 201 {
            return Err(PublishError(format!("HTTP {status}")));
        }
        let created: Value =
            response.json().await.map_err(|_| PublishError("the answer is unreadable".into()))?;
        created["runId"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| PublishError("the answer names no run".into()))
    }
}
