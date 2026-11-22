use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct AssistantName {
    #[serde(rename = "name")]
    pub name: String,
}
impl AssistantName {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
