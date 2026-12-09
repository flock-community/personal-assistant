use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct EventDraft {
    #[serde(rename = "calendarId")]
    pub calendar_id: String,
    #[serde(rename = "title")]
    pub title: String,
    #[serde(rename = "start")]
    pub start: String,
    #[serde(rename = "end")]
    pub end: String,
    #[serde(rename = "allDay")]
    pub all_day: bool,
    #[serde(rename = "location")]
    pub location: Option<String>,
    #[serde(rename = "notes")]
    pub notes: Option<String>,
}
impl EventDraft {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
