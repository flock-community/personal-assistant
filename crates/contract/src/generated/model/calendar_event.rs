use super::super::wirespec::*;
use regex;
use super::instant::Instant;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct CalendarEvent {
    #[serde(rename = "id")]
    pub id: String,
    #[serde(rename = "calendarId")]
    pub calendar_id: String,
    #[serde(rename = "title")]
    pub title: String,
    #[serde(rename = "start")]
    pub start: Instant,
    #[serde(rename = "end")]
    pub end: Instant,
    #[serde(rename = "allDay")]
    pub all_day: bool,
    #[serde(rename = "location")]
    pub location: Option<String>,
    #[serde(rename = "notes")]
    pub notes: Option<String>,
    #[serde(rename = "writable")]
    pub writable: bool,
    #[serde(rename = "attendees")]
    pub attendees: Option<Vec<String>>,
}
impl CalendarEvent {
    pub fn validate(&self) -> Vec<String> {
        return vec![if !self.start.validate() { vec![String::from("start")] } else { Vec::<String>::new() }.as_slice(), if !self.end.validate() { vec![String::from("end")] } else { Vec::<String>::new() }.as_slice()].concat();
    }
}
