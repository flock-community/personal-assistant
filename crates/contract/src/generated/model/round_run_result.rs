use super::super::wirespec::*;
use regex;
use super::round::Round;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct RoundRunResult {
    #[serde(rename = "ran")]
    pub ran: bool,
    #[serde(rename = "round")]
    pub round: Option<Round>,
    #[serde(rename = "skipped")]
    pub skipped: Option<String>,
}
impl RoundRunResult {
    pub fn validate(&self) -> Vec<String> {
        return self.round.as_ref().map(|it| it.validate().iter().map(|e| format!("round.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new());
    }
}
