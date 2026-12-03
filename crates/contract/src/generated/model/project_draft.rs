use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ProjectDraft {
    #[serde(rename = "title")]
    pub title: String,
    #[serde(rename = "description")]
    pub description: Option<String>,
}
impl ProjectDraft {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
