use super::super::wirespec::*;
use regex;
use super::session_id::SessionId;
use super::message_id::MessageId;
use super::approval_id::ApprovalId;
use super::approval_choice::ApprovalChoice;
use super::instant::Instant;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Disclosure {
    #[serde(rename = "disclosureId")]
    pub disclosure_id: String,
    #[serde(rename = "sessionId")]
    pub session_id: Option<SessionId>,
    #[serde(rename = "replyId")]
    pub reply_id: Option<MessageId>,
    #[serde(rename = "connector")]
    pub connector: String,
    #[serde(rename = "tool")]
    pub tool: String,
    #[serde(rename = "arguments")]
    pub arguments: String,
    #[serde(rename = "destination")]
    pub destination: Option<String>,
    #[serde(rename = "approvalId")]
    pub approval_id: ApprovalId,
    #[serde(rename = "choice")]
    pub choice: ApprovalChoice,
    #[serde(rename = "disclosedAt")]
    pub disclosed_at: Instant,
}
impl Disclosure {
    pub fn validate(&self) -> Vec<String> {
        return vec![self.session_id.as_ref().map(|it| if !it.validate() { vec![String::from("sessionId")] } else { Vec::<String>::new() }).unwrap_or(Vec::<String>::new()).as_slice(), self.reply_id.as_ref().map(|it| if !it.validate() { vec![String::from("replyId")] } else { Vec::<String>::new() }).unwrap_or(Vec::<String>::new()).as_slice(), if !self.approval_id.validate() { vec![String::from("approvalId")] } else { Vec::<String>::new() }.as_slice(), if !self.disclosed_at.validate() { vec![String::from("disclosedAt")] } else { Vec::<String>::new() }.as_slice()].concat();
    }
}
