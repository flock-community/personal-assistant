use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct RelationLink {
    #[serde(rename = "factId")]
    pub fact_id: String,
    #[serde(rename = "statement")]
    pub statement: String,
    #[serde(rename = "relationId")]
    pub relation_id: String,
    #[serde(rename = "name")]
    pub name: String,
}
impl RelationLink {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
