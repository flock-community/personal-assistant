use super::super::wirespec::*;
use regex;
use super::session_id::SessionId;
use super::message_id::MessageId;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SendMessagesReceipt {
    #[serde(rename = "sessionId")]
    pub session_id: SessionId,
    #[serde(rename = "accepted")]
    pub accepted: Vec<MessageId>,
}
impl SendMessagesReceipt {
    pub fn validate(&self) -> Vec<String> {
        return vec![if !self.session_id.validate() { vec![String::from("sessionId")] } else { Vec::<String>::new() }.as_slice(), self.accepted.iter().enumerate().flat_map(|(i, el)| if !el.validate() { vec![format!("accepted[{}]", i)] } else { Vec::<String>::new() }).collect::<Vec<_>>().as_slice()].concat();
    }
}
