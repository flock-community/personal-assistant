use super::super::wirespec::*;
use regex;
use super::blocked_kind::BlockedKind;
use super::session_id::SessionId;
use super::instant::Instant;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct BlockedCall {
    #[serde(rename = "kind")]
    pub kind: BlockedKind,
    #[serde(rename = "target")]
    pub target: String,
    #[serde(rename = "arguments")]
    pub arguments: String,
    #[serde(rename = "sessionId")]
    pub session_id: Option<SessionId>,
    #[serde(rename = "blockedAt")]
    pub blocked_at: Instant,
}
impl BlockedCall {
    pub fn validate(&self) -> Vec<String> {
        return vec![self.session_id.as_ref().map(|it| if !it.validate() { vec![String::from("sessionId")] } else { Vec::<String>::new() }).unwrap_or(Vec::<String>::new()).as_slice(), if !self.blocked_at.validate() { vec![String::from("blockedAt")] } else { Vec::<String>::new() }.as_slice()].concat();
    }
}
