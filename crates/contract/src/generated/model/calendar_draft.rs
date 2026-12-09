use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct CalendarDraft {
    #[serde(rename = "name")]
    pub name: String,
    #[serde(rename = "colour")]
    pub colour: Option<String>,
    #[serde(rename = "assistantReads")]
    pub assistant_reads: Option<bool>,
}
impl CalendarDraft {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
