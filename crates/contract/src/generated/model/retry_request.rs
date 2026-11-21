use super::super::wirespec::*;
use regex;
use super::message_id::MessageId;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct RetryRequest {
    #[serde(rename = "answers")]
    pub answers: Vec<MessageId>,
}
impl RetryRequest {
    pub fn validate(&self) -> Vec<String> {
        return self.answers.iter().enumerate().flat_map(|(i, el)| if !el.validate() { vec![format!("answers[{}]", i)] } else { Vec::<String>::new() }).collect::<Vec<_>>();
    }
}
