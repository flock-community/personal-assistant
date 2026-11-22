use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct AuditPage {
    #[serde(rename = "path")]
    pub path: String,
    #[serde(rename = "title")]
    pub title: String,
    #[serde(rename = "markdown")]
    pub markdown: String,
}
impl AuditPage {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
