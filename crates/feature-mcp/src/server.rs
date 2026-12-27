use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use pa_application::port::outbound::{BlockedCallLog, Connector, ConnectorError};
use pa_domain::connector::{ApprovalChoice, ConnectorTool, ToolKind};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::client::{Mcp, McpError};

/// What comes before the user's name of a server in the name of its Connector, so it never has the name of one we ship.
const PREFIX: &str = "mcp-";
const MAX_NAME_CHARS: usize = 20;
/// The longest function name model servers take.
const MAX_MODEL_NAME_CHARS: usize = 64;
/// A longer description is cut, and a tool with a longer schema is left out: both take room in the Context.
const MAX_DESCRIPTION_CHARS: usize = 600;
const MAX_SCHEMA_BYTES: usize = 4_000;
const CALL_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Use {
    Off,
    Lookup,
    OutwardAct,
}

impl Use {
    pub fn value(self) -> &'static str {
        match self {
            Use::Off => "off",
            Use::Lookup => "lookup",
            Use::OutwardAct => "outward-act",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Use::Off, Use::Lookup, Use::OutwardAct].into_iter().find(|kind| kind.value() == value)
    }
}

/// One tool as the server described it when the user added the server or read its tools again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub schema: String,
    /// The server says that it only reads. Shown to the user, and nothing else follows from it.
    pub says_read_only: bool,
    #[serde(rename = "use")]
    pub used: Use,
}

impl Tool {
    /// None for a tool that cannot be offered to the model as it is.
    fn read(connector: &str, listed: &Value) -> Option<Self> {
        let name = listed["name"].as_str()?;
        let fits = connector.len() + 1 + name.len() <= MAX_MODEL_NAME_CHARS;
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
        let schema = listed["inputSchema"].is_object().then(|| listed["inputSchema"].to_string())?;
        if name.is_empty() || !fits || !name.chars().all(plain) || schema.len() > MAX_SCHEMA_BYTES {
            return None;
        }
        Some(Self {
            name: name.into(),
            description: listed["description"]
                .as_str()
                .unwrap_or_default()
                .chars()
                .take(MAX_DESCRIPTION_CHARS)
                .collect(),
            schema,
            says_read_only: listed["annotations"]["readOnlyHint"].as_bool().unwrap_or(false),
            used: Use::OutwardAct,
        })
    }

    /// Whether the server still describes the tool the same way.
    fn same_as(&self, other: &Tool) -> bool {
        Tool { used: self.used, ..other.clone() } == *self
    }
}

/// A server as it is stored. The address and the token are secret: an address can carry a key.
#[derive(Clone, Serialize, Deserialize)]
pub struct Record {
    pub name: String,
    pub url: String,
    pub token: Option<String>,
    pub tools: Vec<Tool>,
    /// How many tools the server lists that cannot be offered.
    pub left_out: usize,
}

/// A server the user added, as a Connector.
pub struct Server {
    pub record: Record,
    connector: String,
    client: Arc<Mcp>,
}

impl Server {
    pub fn new(record: Record, blocked: Arc<dyn BlockedCallLog>) -> Result<Self, String> {
        let client = Mcp::new(&record.url, record.token.as_deref(), CALL_TIMEOUT, blocked)?;
        Ok(Self { connector: format!("{PREFIX}{}", record.name), client: Arc::new(client), record })
    }

    pub fn origin(&self) -> String {
        origin(&self.record.url)
    }

    /// The same server with the use of some tools changed.
    pub fn with_uses(&self, uses: &[(String, Use)]) -> Self {
        let mut record = self.record.clone();
        for tool in &mut record.tools {
            if let Some((_, used)) = uses.iter().find(|(name, _)| *name == tool.name) {
                tool.used = *used;
            }
        }
        Self { record, connector: self.connector.clone(), client: self.client.clone() }
    }

    /// The same server with the tools it lists now. One the server describes as before keeps the user's choice.
    pub async fn with_tools_read(&self) -> Result<Self, McpError> {
        let listed = self.client.list_tools().await?;
        let mut names = HashSet::new();
        let mut tools: Vec<Tool> =
            listed.iter().filter_map(|tool| Tool::read(&self.connector, tool)).collect();
        tools.retain(|tool| names.insert(tool.name.clone()));
        for tool in &mut tools {
            if let Some(before) = self.record.tools.iter().find(|before| before.same_as(tool)) {
                tool.used = before.used;
            }
        }
        let left_out = listed.len() - tools.len();
        let record = Record { tools, left_out, ..self.record.clone() };
        Ok(Self { record, connector: self.connector.clone(), client: self.client.clone() })
    }
}

#[async_trait]
impl Connector for Server {
    fn name(&self) -> &str {
        &self.connector
    }

    /// The model is never offered "always" for a tool we did not write (ADR 0094).
    fn tools(&self) -> Vec<ConnectorTool> {
        let used = self.record.tools.iter().filter(|tool| tool.used != Use::Off);
        used.map(|tool| ConnectorTool {
            name: tool.name.clone(),
            description: tool.description.clone(),
            parameters_schema: tool.schema.clone(),
            kind: if tool.used == Use::Lookup { ToolKind::Lookup } else { ToolKind::OutwardAct },
            choices: vec![ApprovalChoice::Once, ApprovalChoice::Session],
        })
        .collect()
    }

    async fn call(&self, tool: &str, arguments: &str) -> Result<String, ConnectorError> {
        let arguments: Value = serde_json::from_str(arguments)
            .ok()
            .filter(Value::is_object)
            .ok_or_else(|| ConnectorError("The arguments are not a JSON object".into()))?;
        let result =
            self.client.call_tool(tool, &arguments).await.map_err(|e| ConnectorError(e.to_string()))?;
        Ok(text(&result))
    }
}

/// What the model is told of a result: its texts, and how many parts were something else.
fn text(result: &Value) -> String {
    let parts = result["content"].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut lines: Vec<String> = Vec::new();
    if result["isError"] == true {
        lines.push("The tool reported an error:".into());
    }
    lines.extend(parts.iter().filter_map(|part| part["text"].as_str()).map(Into::into));
    let others = parts.iter().filter(|part| !part["text"].is_string()).count();
    if others > 0 {
        lines.push(format!("[{others} part(s) that are not text are left out.]"));
    }
    if parts.is_empty() && !result["structuredContent"].is_null() {
        lines.push(result["structuredContent"].to_string());
    }
    if lines.is_empty() { "The tool returned nothing.".into() } else { lines.join("\n") }
}

/// The name as the user reads it in an Approval: at most 20 lowercase letters, digits and dashes.
pub fn checked_name(entered: &str) -> Result<String, String> {
    let name = entered.trim().to_lowercase().replace(' ', "-");
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if name.is_empty() || name.len() > MAX_NAME_CHARS || !name.chars().all(plain) {
        return Err(format!("Enter a name of at most {MAX_NAME_CHARS} letters, digits and dashes."));
    }
    Ok(name)
}

/// An https address, or http when the server is on this machine or the local network: over http, everyone on the way
/// reads the token and the arguments.
pub fn checked_url(entered: &str) -> Result<String, String> {
    let url = Url::parse(entered.trim())
        .map_err(|_| "Enter the full address, such as https://example.com/mcp.".to_string())?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Leave the name and password out of the address.".into());
    }
    match url.scheme() {
        "https" => Ok(url.into()),
        "http" if url.host_str().is_some_and(is_local) => Ok(url.into()),
        "http" => Err("An http address works only on this machine or the local network. Use https.".into()),
        _ => Err("The address must start with https://.".into()),
    }
}

fn is_local(host: &str) -> bool {
    use std::net::IpAddr;
    match host.trim_matches(['[', ']']).parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private(),
        Ok(IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unique_local(),
        Err(_) => host == "localhost" || host.ends_with(".local"),
    }
}

/// What the page shows of an address: a path or a query can hold a key.
pub fn origin(url: &str) -> String {
    Url::parse(url).map(|url| url.origin().ascii_serialization()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_https_or_on_this_machine_or_the_local_network() {
        for good in [
            "https://mcp.example.com/mcp",
            "http://localhost:8123/mcp",
            "http://127.0.0.1/mcp",
            "http://[::1]:9/mcp",
            "http://192.168.1.4:8123/api/mcp",
            "http://homeassistant.local:8123/api/mcp",
        ] {
            assert!(checked_url(good).is_ok(), "{good}");
        }
        for bad in
            ["http://example.com/mcp", "http://8.8.8.8/", "ftp://localhost/", "https://a:b@x.com/", "x"]
        {
            assert!(checked_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_name_becomes_lowercase_with_dashes_or_is_refused() {
        assert_eq!(checked_name(" Home Assistant ").unwrap(), "home-assistant");
        for bad in ["", "a_b", "é", "a-name-of-21-letters-x"] {
            assert!(checked_name(bad).is_err(), "{bad}");
        }
    }
}
