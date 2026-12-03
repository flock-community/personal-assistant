use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SyncSettings {
    #[serde(rename = "keepAll")]
    pub keep_all: bool,
    #[serde(rename = "projectIds")]
    pub project_ids: Option<Vec<String>>,
    #[serde(rename = "intervalMinutes")]
    pub interval_minutes: i64,
    #[serde(rename = "unkept")]
    pub unkept: Option<String>,
}
impl SyncSettings {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
