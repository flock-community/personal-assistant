use super::super::wirespec::*;
use regex;
use super::sync_interval::SyncInterval;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SyncSettings {
    #[serde(rename = "keepAll")]
    pub keep_all: bool,
    #[serde(rename = "projectIds")]
    pub project_ids: Option<Vec<String>>,
    #[serde(rename = "intervalMinutes")]
    pub interval_minutes: SyncInterval,
    #[serde(rename = "unkept")]
    pub unkept: Option<String>,
}
impl SyncSettings {
    pub fn validate(&self) -> Vec<String> {
        return if !self.interval_minutes.validate() { vec![String::from("intervalMinutes")] } else { Vec::<String>::new() };
    }
}
