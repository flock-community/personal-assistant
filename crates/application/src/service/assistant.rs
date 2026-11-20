use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::connector::{ModelTool, ToolCall, ToolExchange};
use pa_domain::context::assistant_name;
use serde_json::Value;

use crate::port::inbound::Assistant;
use crate::port::outbound::{AssistantNameStore, StoreError};

/// The assistant's name (ADR 0055): the one the user gave, in the client or by asking in a Session, else the
/// configured one.
pub struct AssistantService {
    store: Arc<dyn AssistantNameStore>,
    configured: String,
}

impl AssistantService {
    pub fn new(store: Arc<dyn AssistantNameStore>, configured: String) -> Self {
        Self { store, configured }
    }

    pub fn current(&self) -> Result<String, StoreError> {
        Ok(self.store.assistant_name()?.unwrap_or_else(|| self.configured.clone()))
    }

    pub fn set_name(&self, raw: &str) -> Result<Option<String>, StoreError> {
        let Some(name) = assistant_name(raw) else { return Ok(None) };
        self.store.set_assistant_name(&name)?;
        tracing::info!("assistant renamed");
        Ok(Some(name))
    }
}

/// The tool the model calls when the user asks it to go by another name. Not a Connector: nothing leaves the machine,
/// so it asks for no Approval.
pub const RENAME_TOOL: &str = "rename_assistant";

impl AssistantService {
    pub fn tool() -> ModelTool {
        ModelTool {
            name: RENAME_TOOL.into(),
            description: "Change your own name, only when the user asks you to go by another name.".into(),
            parameters_schema: r#"{"type":"object","properties":{"name":{"type":"string","description":"The new name, as the user gave it"}},"required":["name"]}"#.into(),
        }
    }

    /// Renames on the model's call. While the model reads Connector content, the call may come from that content
    /// rather than the user, so nothing changes.
    pub fn answer(&self, call: ToolCall, tainted: bool) -> Result<ToolExchange, StoreError> {
        if tainted {
            return Ok(ToolExchange::told(
                call,
                "Not renamed: this turn holds outside content. The user can rename you in the settings.",
            ));
        }
        let requested = serde_json::from_str::<Value>(&call.arguments)
            .ok()
            .and_then(|v| v.get("name").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_default();
        let result = match self.set_name(&requested)? {
            Some(name) => format!("Renamed. Your name is now {name}."),
            None => "Not renamed: a name is 1 to 40 characters on one line.".into(),
        };
        Ok(ToolExchange::told(call, result))
    }
}

#[async_trait]
impl Assistant for AssistantService {
    async fn name(&self) -> Result<String, StoreError> {
        self.current()
    }

    async fn rename(&self, name: &str) -> Result<Option<String>, StoreError> {
        self.set_name(name)
    }
}
