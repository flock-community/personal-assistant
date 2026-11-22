use super::super::wirespec::*;
use regex;
use super::calendar_event::CalendarEvent;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Calendar {
    #[serde(rename = "configured")]
    pub configured: bool,
    #[serde(rename = "events")]
    pub events: Option<Vec<CalendarEvent>>,
}
impl Calendar {
    pub fn validate(&self) -> Vec<String> {
        return self.events.as_ref().map(|it| it.iter().enumerate().flat_map(|(i1, el1)| el1.validate().iter().map(|e| format!("events[{}].{}", i1, e)).collect::<Vec<_>>()).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new());
    }
}
