use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use pa_application::port::outbound::{BlockedCallLog, Connector, ConnectorError};
use pa_domain::connector::{ApprovalChoice, ConnectorTool, ToolKind};
use serde_json::Value;

use crate::outbound::egress::{Egress, GuardedClient};

const MAX_QUERY_CHARS: usize = 200;
const MAX_RESULTS: u64 = 10;
const MAX_BODY_BYTES: u64 = 2_000_000;

/// Web search through a SearXNG instance (ADR 0054). The query comes from the conversation and could carry data
/// out, so it is a Lookup that offers Once only: text injected through a result cannot send a query unseen.
pub struct WebSearchConnector {
    client: GuardedClient,
    base: String,
}

impl WebSearchConnector {
    pub fn new(base_url: &str, blocked: Arc<dyn BlockedCallLog>) -> Result<Self, String> {
        if !reqwest::Url::parse(base_url).is_ok_and(|url| matches!(url.scheme(), "http" | "https")) {
            return Err("connectors.web_search.url is not an http(s) address".into());
        }
        let client = Egress::allowing([base_url], blocked)
            .client(|builder| {
                builder.connect_timeout(Duration::from_secs(5)).timeout(Duration::from_secs(15))
            })
            .map_err(|_| "could not build the HTTP client".to_string())?;
        Ok(Self { client, base: base_url.trim_end_matches('/').into() })
    }
}

fn failed(text: &str) -> ConnectorError {
    ConnectorError(text.into())
}

#[async_trait]
impl Connector for WebSearchConnector {
    fn name(&self) -> &str {
        "web"
    }

    fn tools(&self) -> Vec<ConnectorTool> {
        vec![ConnectorTool {
            name: "search".into(),
            description: "Search the web for up-to-date information. Sends the query to a search engine outside this machine, so put only what the search needs in it, never names, addresses or other private details from the conversation. Returns title, address and snippet per hit.".into(),
            parameters_schema: r#"{"type":"object","properties":{"query":{"type":"string","description":"Search words, at most 200 characters"},"max_results":{"type":"integer","description":"Number of hits, 1 to 10. Default 5."}},"required":["query"]}"#.into(),
            kind: ToolKind::Lookup,
            choices: vec![ApprovalChoice::Once],
            editable: false,
        }]
    }

    async fn unreachable(&self) -> Option<String> {
        let answered = match self.client.get(format!("{}/healthz", self.base)) {
            Ok(request) => {
                request.timeout(Duration::from_secs(3)).send().await.is_ok_and(|r| r.status().is_success())
            }
            Err(_) => false,
        };
        let address = self.base.split_once("://").map_or(self.base.as_str(), |(_, rest)| rest);
        (!answered).then(|| {
            format!(
                "SearXNG is not reachable at {address}. Run `make searxng` (needs Docker or Podman running)."
            )
        })
    }

    async fn call(&self, tool: &str, arguments: &str) -> Result<String, ConnectorError> {
        if tool != "search" {
            return Err(failed("That is not a tool of this Connector"));
        }
        let arguments: Value = serde_json::from_str(arguments)
            .ok()
            .filter(Value::is_object)
            .ok_or_else(|| failed("The arguments are not a JSON object"))?;
        let query = arguments["query"].as_str().map(str::trim).filter(|q| !q.is_empty());
        let query = query.ok_or_else(|| failed("The query is missing"))?;
        if query.chars().count() > MAX_QUERY_CHARS {
            return Err(failed("The query is longer than 200 characters"));
        }
        let count = arguments["max_results"].as_u64().unwrap_or(5).clamp(1, MAX_RESULTS);
        let mut url = reqwest::Url::parse(&format!("{}/search", self.base))
            .map_err(|_| failed("The search address is not valid"))?;
        url.query_pairs_mut().append_pair("q", query).append_pair("format", "json");
        let response = self
            .client
            .get(url)
            .map_err(|_| failed("The search address is not allowed"))?
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| {
                failed(if e.is_timeout() {
                    "The search timed out"
                } else if e.is_connect() {
                    "The search service is not reachable, so web search is unavailable now"
                } else {
                    "The search failed"
                })
            })?;
        if !response.status().is_success() {
            tracing::debug!(connector = "web", status = response.status().as_u16(), "connector call failed");
            return Err(failed(
                "The search service refused the request, or JSON is not enabled in its search.formats",
            ));
        }
        if response.content_length().is_some_and(|length| length > MAX_BODY_BYTES) {
            return Err(failed("The search answer is too long"));
        }
        let body: Value = response.json().await.map_err(|_| failed("The search answer is unreadable"))?;
        let hits: Vec<String> = body["results"]
            .as_array()
            .into_iter()
            .flatten()
            .take(count as usize)
            .map(|hit| {
                let field = |name| hit[name].as_str().unwrap_or_default();
                format!("{}\n{}\n{}", field("title"), field("url"), field("content"))
            })
            .collect();
        Ok(if hits.is_empty() { "No results.".into() } else { hits.join("\n\n") })
    }
}
