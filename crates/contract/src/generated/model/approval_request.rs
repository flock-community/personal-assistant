use super::super::wirespec::*;
use regex;
use super::approval_id::ApprovalId;
use super::session_id::SessionId;
use super::tool_kind::ToolKind;
use super::approval_choice::ApprovalChoice;
use super::instant::Instant;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ApprovalRequest {
    #[serde(rename = "approvalId")]
    pub approval_id: ApprovalId,
    #[serde(rename = "group")]
    pub group: ApprovalId,
    #[serde(rename = "sessionId")]
    pub session_id: SessionId,
    #[serde(rename = "connector")]
    pub connector: String,
    #[serde(rename = "tool")]
    pub tool: String,
    #[serde(rename = "kind")]
    pub kind: ToolKind,
    #[serde(rename = "arguments")]
    pub arguments: String,
    #[serde(rename = "diff")]
    pub diff: Option<String>,
    #[serde(rename = "editable")]
    pub editable: bool,
    #[serde(rename = "offered")]
    pub offered: Vec<ApprovalChoice>,
    #[serde(rename = "requestedAt")]
    pub requested_at: Instant,
}
impl ApprovalRequest {
    pub fn validate(&self) -> Vec<String> {
        return vec![if !self.approval_id.validate() { vec![String::from("approvalId")] } else { Vec::<String>::new() }.as_slice(), if !self.group.validate() { vec![String::from("group")] } else { Vec::<String>::new() }.as_slice(), if !self.session_id.validate() { vec![String::from("sessionId")] } else { Vec::<String>::new() }.as_slice(), if !self.requested_at.validate() { vec![String::from("requestedAt")] } else { Vec::<String>::new() }.as_slice()].concat();
    }
}
