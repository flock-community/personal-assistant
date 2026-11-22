use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct TranscriptionSettings {
    #[serde(rename = "enabled")]
    pub enabled: Option<bool>,
    #[serde(rename = "model")]
    pub model: Option<String>,
    #[serde(rename = "idleMinutes")]
    pub idle_minutes: Option<i64>,
}
impl TranscriptionSettings {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
