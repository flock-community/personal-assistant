use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ReplacedFields {
    #[serde(rename = "title")]
    pub title: Option<String>,
    #[serde(rename = "description")]
    pub description: Option<String>,
    #[serde(rename = "due")]
    pub due: Option<String>,
}
impl ReplacedFields {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
