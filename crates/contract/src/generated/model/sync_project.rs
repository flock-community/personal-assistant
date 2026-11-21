use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SyncProject {
    #[serde(rename = "projectId")]
    pub project_id: String,
    #[serde(rename = "name")]
    pub name: String,
    #[serde(rename = "chosen")]
    pub chosen: bool,
}
impl SyncProject {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
