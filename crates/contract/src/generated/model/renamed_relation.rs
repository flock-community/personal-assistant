use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct RenamedRelation {
    #[serde(rename = "relationId")]
    pub relation_id: String,
    #[serde(rename = "name")]
    pub name: String,
}
impl RenamedRelation {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
