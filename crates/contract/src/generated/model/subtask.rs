use super::super::wirespec::*;
use regex;
use super::replaced_fields::ReplacedFields;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Subtask {
    #[serde(rename = "subtaskId")]
    pub subtask_id: String,
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "title")]
    pub title: String,
    #[serde(rename = "description")]
    pub description: String,
    #[serde(rename = "done")]
    pub done: bool,
    #[serde(rename = "due")]
    pub due: Option<String>,
    #[serde(rename = "linked")]
    pub linked: Option<String>,
    #[serde(rename = "pending")]
    pub pending: bool,
    #[serde(rename = "deleting")]
    pub deleting: bool,
    #[serde(rename = "notice")]
    pub notice: Option<String>,
    #[serde(rename = "repeats")]
    pub repeats: Option<String>,
    #[serde(rename = "replaced")]
    pub replaced: Option<ReplacedFields>,
    #[serde(rename = "below")]
    pub below: Vec<String>,
}
impl Subtask {
    pub fn validate(&self) -> Vec<String> {
        return self.replaced.as_ref().map(|it| it.validate().iter().map(|e| format!("replaced.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new());
    }
}
