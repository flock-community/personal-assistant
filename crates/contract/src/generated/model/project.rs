use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Project {
    #[serde(rename = "projectId")]
    pub project_id: String,
    #[serde(rename = "title")]
    pub title: String,
    #[serde(rename = "description")]
    pub description: String,
    #[serde(rename = "archived")]
    pub archived: bool,
    #[serde(rename = "linked")]
    pub linked: Option<String>,
}
impl Project {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
