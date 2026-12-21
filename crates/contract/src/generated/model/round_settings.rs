use super::super::wirespec::*;
use regex;
use super::round_sources::RoundSources;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct RoundSettings {
    #[serde(rename = "enabled")]
    pub enabled: Option<bool>,
    #[serde(rename = "developments")]
    pub developments: Option<bool>,
    #[serde(rename = "intervalMinutes")]
    pub interval_minutes: Option<i64>,
    #[serde(rename = "idleMinutes")]
    pub idle_minutes: Option<i64>,
    #[serde(rename = "quietStart")]
    pub quiet_start: Option<i64>,
    #[serde(rename = "quietEnd")]
    pub quiet_end: Option<i64>,
    #[serde(rename = "lookbackHours")]
    pub lookback_hours: Option<i64>,
    #[serde(rename = "maxRoundSeconds")]
    pub max_round_seconds: Option<i64>,
    #[serde(rename = "sources")]
    pub sources: Option<RoundSources>,
}
impl RoundSettings {
    pub fn validate(&self) -> Vec<String> {
        return self.sources.as_ref().map(|it| it.validate().iter().map(|e| format!("sources.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new());
    }
}
