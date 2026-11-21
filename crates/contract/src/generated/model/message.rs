use super::super::wirespec::*;
use regex;
use super::user_message::UserMessage;
use super::assistant_message::AssistantMessage;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(tag = "type")]
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    UserMessage(UserMessage),
    AssistantMessage(AssistantMessage),
}
impl Default for Message { fn default() -> Self { Message::UserMessage(Default::default()) } }
