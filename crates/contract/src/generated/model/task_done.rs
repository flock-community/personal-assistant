use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct TaskDone {
    #[serde(rename = "done")]
    pub done: bool,
}
impl TaskDone {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
