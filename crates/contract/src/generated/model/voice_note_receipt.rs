use super::super::wirespec::*;
use regex;
use super::message_id::MessageId;
use super::session_id::SessionId;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct VoiceNoteReceipt {
    #[serde(rename = "messageId")]
    pub message_id: MessageId,
    #[serde(rename = "sessionId")]
    pub session_id: Option<SessionId>,
}
impl VoiceNoteReceipt {
    pub fn validate(&self) -> Vec<String> {
        return vec![if !self.message_id.validate() { vec![String::from("messageId")] } else { Vec::<String>::new() }.as_slice(), self.session_id.as_ref().map(|it| if !it.validate() { vec![String::from("sessionId")] } else { Vec::<String>::new() }).unwrap_or(Vec::<String>::new()).as_slice()].concat();
    }
}
