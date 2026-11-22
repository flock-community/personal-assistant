use super::super::wirespec::*;
use regex;
use super::recall_tuning::RecallTuning;
use super::context_part_switches::ContextPartSwitches;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ContextSettings {
    #[serde(rename = "window")]
    pub window: Option<i64>,
    #[serde(rename = "reply")]
    pub reply: Option<i64>,
    #[serde(rename = "framing")]
    pub framing: Option<i64>,
    #[serde(rename = "preferences")]
    pub preferences: Option<i64>,
    #[serde(rename = "backstory")]
    pub backstory: Option<i64>,
    #[serde(rename = "thread")]
    pub thread: Option<i64>,
    #[serde(rename = "recalled")]
    pub recalled: Option<i64>,
    #[serde(rename = "sessionState")]
    pub session_state: Option<i64>,
    #[serde(rename = "minTurns")]
    pub min_turns: Option<i64>,
    #[serde(rename = "dropBlock")]
    pub drop_block: Option<i64>,
    #[serde(rename = "part5Floor")]
    pub part5_floor: Option<i64>,
    #[serde(rename = "chunk")]
    pub chunk: Option<i64>,
    #[serde(rename = "calendar")]
    pub calendar: Option<i64>,
    #[serde(rename = "vault")]
    pub vault: Option<i64>,
    #[serde(rename = "connectorResult")]
    pub connector_result: Option<i64>,
    #[serde(rename = "recall")]
    pub recall: Option<RecallTuning>,
    #[serde(rename = "parts")]
    pub parts: Option<ContextPartSwitches>,
}
impl ContextSettings {
    pub fn validate(&self) -> Vec<String> {
        return vec![self.recall.as_ref().map(|it| it.validate().iter().map(|e| format!("recall.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.parts.as_ref().map(|it| it.validate().iter().map(|e| format!("parts.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice()].concat();
    }
}
