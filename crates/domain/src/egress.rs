//! Blocked Calls (ADR 0031): what tried to reach outside the machine without anything the user allowed covering it,
//! and was stopped before anything was sent.

use chrono::{DateTime, Utc};

use crate::model::SessionId;

/// What a Blocked Call keeps of the tool name the model wrote, in characters.
pub const MAX_TARGET: usize = 200;

/// What a Blocked Call keeps of the arguments the model wrote, in characters.
pub const MAX_ARGUMENTS: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockedKind {
    /// The model asked for a tool that is not on offer.
    Tool,
    /// An HTTP request or redirect to an origin outside the Egress Allowlist.
    Host,
}

impl BlockedKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Tool => "TOOL",
            Self::Host => "HOST",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "TOOL" => Some(Self::Tool),
            "HOST" => Some(Self::Host),
            _ => None,
        }
    }
}

/// Personal Data: a tool name and its arguments are model output written from the conversation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockedCall {
    pub kind: BlockedKind,
    /// The tool name the model asked for, or the origin of the address: scheme, host and port, never a path or a query,
    /// which can carry a secret such as the calendar address.
    pub target: String,
    /// The arguments the model gave, cut to [`MAX_ARGUMENTS`]. Empty for a host.
    pub arguments: String,
    /// The Session the model asked in. None for a host.
    pub session_id: Option<SessionId>,
    pub blocked_at: DateTime<Utc>,
}

impl BlockedCall {
    pub fn tool(session_id: &SessionId, name: &str, arguments: &str, at: DateTime<Utc>) -> Self {
        Self {
            kind: BlockedKind::Tool,
            target: cut(name, MAX_TARGET),
            arguments: cut(arguments, MAX_ARGUMENTS),
            session_id: Some(session_id.clone()),
            blocked_at: at,
        }
    }

    pub fn host(origin: &str, at: DateTime<Utc>) -> Self {
        Self {
            kind: BlockedKind::Host,
            target: cut(origin, MAX_TARGET),
            arguments: String::new(),
            session_id: None,
            blocked_at: at,
        }
    }
}

fn cut(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_call_keeps_its_name_and_arguments_cut_on_a_character_boundary() {
        let long = "é".repeat(MAX_ARGUMENTS + 5);
        let call = BlockedCall::tool(&SessionId("s".into()), "web_fetch", &long, DateTime::UNIX_EPOCH);
        assert_eq!(call.target, "web_fetch");
        assert_eq!(call.arguments.chars().count(), MAX_ARGUMENTS + 1);
        assert!(call.arguments.ends_with('…'));
        assert_eq!(call.session_id, Some(SessionId("s".into())));
    }

    #[test]
    fn a_host_has_no_arguments_and_no_session() {
        let call = BlockedCall::host("https://example.com", DateTime::UNIX_EPOCH);
        assert_eq!((call.kind, call.arguments.as_str(), call.session_id), (BlockedKind::Host, "", None));
    }

    #[test]
    fn a_kind_reads_back_from_its_name() {
        for kind in [BlockedKind::Tool, BlockedKind::Host] {
            assert_eq!(BlockedKind::from_name(kind.name()), Some(kind));
        }
    }
}
