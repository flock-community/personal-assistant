use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct CalendarSettings {
    #[serde(rename = "enabled")]
    pub enabled: Option<bool>,
    #[serde(rename = "days")]
    pub days: Option<i64>,
}
impl CalendarSettings {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
