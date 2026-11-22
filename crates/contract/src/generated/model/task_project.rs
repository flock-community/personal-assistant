use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct TaskProject {
    #[serde(rename = "projectId")]
    pub project_id: Option<String>,
}
impl TaskProject {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
