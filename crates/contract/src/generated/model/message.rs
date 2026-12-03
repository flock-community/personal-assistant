use super::super::wirespec::*;
use regex;
use super::assistant_message::AssistantMessage;
use super::user_message::UserMessage;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    AssistantMessage(AssistantMessage),
    UserMessage(UserMessage),
}
impl Default for Message { fn default() -> Self { Message::AssistantMessage(Default::default()) } }
