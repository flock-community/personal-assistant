use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ProjectArchived {
    #[serde(rename = "archived")]
    pub archived: bool,
}
impl ProjectArchived {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
