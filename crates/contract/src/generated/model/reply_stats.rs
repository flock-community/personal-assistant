use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ReplyStats {
    #[serde(rename = "promptTokens")]
    pub prompt_tokens: i64,
    #[serde(rename = "completionTokens")]
    pub completion_tokens: i64,
    #[serde(rename = "window")]
    pub window: i64,
    #[serde(rename = "tokensPerSecond")]
    pub tokens_per_second: f64,
}
impl ReplyStats {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
