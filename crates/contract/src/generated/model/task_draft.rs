use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct TaskDraft {
    #[serde(rename = "title")]
    pub title: String,
    #[serde(rename = "description")]
    pub description: Option<String>,
    #[serde(rename = "projectId")]
    pub project_id: Option<String>,
    #[serde(rename = "due")]
    pub due: Option<String>,
}
impl TaskDraft {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
