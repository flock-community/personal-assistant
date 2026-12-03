use super::super::wirespec::*;
use regex;
use super::session_id::SessionId;
use super::client_group_ref::ClientGroupRef;
use super::user_message_input::UserMessageInput;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SendMessages {
    #[serde(rename = "sessionId")]
    pub session_id: Option<SessionId>,
    #[serde(rename = "clientGroupRef")]
    pub client_group_ref: Option<ClientGroupRef>,
    #[serde(rename = "messages")]
    pub messages: Vec<UserMessageInput>,
}
impl SendMessages {
    pub fn validate(&self) -> Vec<String> {
        return vec![self.session_id.as_ref().map(|it| if !it.validate() { vec![String::from("sessionId")] } else { Vec::<String>::new() }).unwrap_or(Vec::<String>::new()).as_slice(), self.client_group_ref.as_ref().map(|it| if !it.validate() { vec![String::from("clientGroupRef")] } else { Vec::<String>::new() }).unwrap_or(Vec::<String>::new()).as_slice(), self.messages.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("messages[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>().as_slice()].concat();
    }
}
