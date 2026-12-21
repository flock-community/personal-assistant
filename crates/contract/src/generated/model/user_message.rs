use super::super::wirespec::*;
use regex;
use super::user_role::UserRole;
use super::message_id::MessageId;
use super::instant::Instant;
use super::attachment::Attachment;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct UserMessage {
    #[serde(rename = "role")]
    pub role: UserRole,
    #[serde(rename = "messageId")]
    pub message_id: MessageId,
    #[serde(rename = "authoredAt")]
    pub authored_at: Instant,
    #[serde(rename = "text")]
    pub text: String,
    #[serde(rename = "mode")]
    pub mode: Option<String>,
    #[serde(rename = "attachments")]
    pub attachments: Option<Vec<Attachment>>,
    #[serde(rename = "interrupted")]
    pub interrupted: Option<bool>,
}
impl UserMessage {
    pub fn validate(&self) -> Vec<String> {
        return vec![if !self.message_id.validate() { vec![String::from("messageId")] } else { Vec::<String>::new() }.as_slice(), if !self.authored_at.validate() { vec![String::from("authoredAt")] } else { Vec::<String>::new() }.as_slice(), self.attachments.as_ref().map(|it| it.iter().enumerate().flat_map(|(i1, el1)| el1.validate().iter().map(|e| format!("attachments[{}].{}", i1, e)).collect::<Vec<_>>()).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice()].concat();
    }
}
