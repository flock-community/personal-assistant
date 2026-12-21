use super::super::wirespec::*;
use regex;
use super::assistant_role::AssistantRole;
use super::message_id::MessageId;
use super::instant::Instant;
use super::recalled_fact::RecalledFact;
use super::link::Link;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct AssistantMessage {
    #[serde(rename = "role")]
    pub role: AssistantRole,
    #[serde(rename = "messageId")]
    pub message_id: MessageId,
    #[serde(rename = "authoredAt")]
    pub authored_at: Instant,
    #[serde(rename = "text")]
    pub text: String,
    #[serde(rename = "answers")]
    pub answers: Vec<MessageId>,
    #[serde(rename = "recalled")]
    pub recalled: Vec<RecalledFact>,
    #[serde(rename = "links")]
    pub links: Vec<Link>,
}
impl AssistantMessage {
    pub fn validate(&self) -> Vec<String> {
        return vec![if !self.message_id.validate() { vec![String::from("messageId")] } else { Vec::<String>::new() }.as_slice(), if !self.authored_at.validate() { vec![String::from("authoredAt")] } else { Vec::<String>::new() }.as_slice(), self.answers.iter().enumerate().flat_map(|(i, el)| if !el.validate() { vec![format!("answers[{}]", i)] } else { Vec::<String>::new() }).collect::<Vec<_>>().as_slice(), self.recalled.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("recalled[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>().as_slice(), self.links.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("links[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>().as_slice()].concat();
    }
}
