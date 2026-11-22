use super::super::wirespec::*;
use regex;
use super::reply_event_kind::ReplyEventKind;
use super::session_id::SessionId;
use super::message_id::MessageId;
use super::reply_stats::ReplyStats;
use super::approval_request::ApprovalRequest;
use super::failure_reason::FailureReason;
use super::memory_shortfall::MemoryShortfall;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ReplyEvent {
    #[serde(rename = "kind")]
    pub kind: ReplyEventKind,
    #[serde(rename = "sessionId")]
    pub session_id: SessionId,
    #[serde(rename = "answers")]
    pub answers: Vec<MessageId>,
    #[serde(rename = "text")]
    pub text: String,
    #[serde(rename = "stats")]
    pub stats: ReplyStats,
    #[serde(rename = "approval")]
    pub approval: Option<ApprovalRequest>,
    #[serde(rename = "failure")]
    pub failure: Option<FailureReason>,
    #[serde(rename = "shortfall")]
    pub shortfall: Option<MemoryShortfall>,
}
impl ReplyEvent {
    pub fn validate(&self) -> Vec<String> {
        return vec![if !self.session_id.validate() { vec![String::from("sessionId")] } else { Vec::<String>::new() }.as_slice(), self.answers.iter().enumerate().flat_map(|(i, el)| if !el.validate() { vec![format!("answers[{}]", i)] } else { Vec::<String>::new() }).collect::<Vec<_>>().as_slice(), self.stats.validate().iter().map(|e| format!("stats.{}", e)).collect::<Vec<_>>().as_slice(), self.approval.as_ref().map(|it| it.validate().iter().map(|e| format!("approval.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.shortfall.as_ref().map(|it| it.validate().iter().map(|e| format!("shortfall.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice()].concat();
    }
}
