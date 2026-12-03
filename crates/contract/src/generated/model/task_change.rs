use super::super::wirespec::*;
use regex;
use super::task_base::TaskBase;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct TaskChange {
    #[serde(rename = "title")]
    pub title: String,
    #[serde(rename = "description")]
    pub description: Option<String>,
    #[serde(rename = "due")]
    pub due: Option<String>,
    #[serde(rename = "base")]
    pub base: Option<TaskBase>,
}
impl TaskChange {
    pub fn validate(&self) -> Vec<String> {
        return self.base.as_ref().map(|it| it.validate().iter().map(|e| format!("base.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new());
    }
}
