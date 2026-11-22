use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ContextPartSwitches {
    #[serde(rename = "backstory")]
    pub backstory: Option<bool>,
    #[serde(rename = "recalled")]
    pub recalled: Option<bool>,
    #[serde(rename = "sessionState")]
    pub session_state: Option<bool>,
    #[serde(rename = "threadSummaries")]
    pub thread_summaries: Option<bool>,
}
impl ContextPartSwitches {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
