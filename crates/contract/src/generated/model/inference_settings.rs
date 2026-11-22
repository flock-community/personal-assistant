use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct InferenceSettings {
    #[serde(rename = "enableThinking")]
    pub enable_thinking: Option<bool>,
}
impl InferenceSettings {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
