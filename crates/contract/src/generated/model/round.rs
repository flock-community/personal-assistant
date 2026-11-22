use super::super::wirespec::*;
use regex;
use super::instant::Instant;
use super::round_outcome::RoundOutcome;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Round {
    #[serde(rename = "id")]
    pub id: String,
    #[serde(rename = "startedAt")]
    pub started_at: Instant,
    #[serde(rename = "endedAt")]
    pub ended_at: Instant,
    #[serde(rename = "outcome")]
    pub outcome: RoundOutcome,
    #[serde(rename = "notes")]
    pub notes: i64,
    #[serde(rename = "tasks")]
    pub tasks: i64,
    #[serde(rename = "events")]
    pub events: i64,
    #[serde(rename = "mails")]
    pub mails: i64,
    #[serde(rename = "model")]
    pub model: Option<String>,
}
impl Round {
    pub fn validate(&self) -> Vec<String> {
        return vec![if !self.started_at.validate() { vec![String::from("startedAt")] } else { Vec::<String>::new() }.as_slice(), if !self.ended_at.validate() { vec![String::from("endedAt")] } else { Vec::<String>::new() }.as_slice()].concat();
    }
}
