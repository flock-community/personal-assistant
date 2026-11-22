use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct TaskBase {
    #[serde(rename = "title")]
    pub title: String,
    #[serde(rename = "description")]
    pub description: String,
    #[serde(rename = "due")]
    pub due: Option<String>,
}
impl TaskBase {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
