use super::super::wirespec::*;
use regex;
use super::round::Round;
use super::instant::Instant;
use super::round_brief::RoundBrief;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct RoundStatus {
    #[serde(rename = "enabled")]
    pub enabled: bool,
    #[serde(rename = "last")]
    pub last: Option<Round>,
    #[serde(rename = "nextDueAt")]
    pub next_due_at: Option<Instant>,
    #[serde(rename = "quiet")]
    pub quiet: bool,
    #[serde(rename = "brief")]
    pub brief: Option<RoundBrief>,
}
impl RoundStatus {
    pub fn validate(&self) -> Vec<String> {
        return vec![self.last.as_ref().map(|it| it.validate().iter().map(|e| format!("last.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.next_due_at.as_ref().map(|it| if !it.validate() { vec![String::from("nextDueAt")] } else { Vec::<String>::new() }).unwrap_or(Vec::<String>::new()).as_slice(), self.brief.as_ref().map(|it| it.validate().iter().map(|e| format!("brief.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice()].concat();
    }
}
