use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct RoundSources {
    #[serde(rename = "vault")]
    pub vault: Option<bool>,
    #[serde(rename = "noteTasks")]
    pub note_tasks: Option<bool>,
    #[serde(rename = "calendar")]
    pub calendar: Option<bool>,
    #[serde(rename = "mail")]
    pub mail: Option<bool>,
}
impl RoundSources {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
