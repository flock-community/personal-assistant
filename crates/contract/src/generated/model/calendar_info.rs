use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct CalendarInfo {
    #[serde(rename = "id")]
    pub id: String,
    #[serde(rename = "name")]
    pub name: String,
    #[serde(rename = "colour")]
    pub colour: Option<String>,
    #[serde(rename = "assistantReads")]
    pub assistant_reads: bool,
    #[serde(rename = "extension")]
    pub extension: Option<String>,
    #[serde(rename = "writable")]
    pub writable: bool,
}
impl CalendarInfo {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
