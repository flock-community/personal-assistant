use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct BuiltInMode {
    #[serde(rename = "name")]
    pub name: String,
    #[serde(rename = "symbol")]
    pub symbol: String,
    #[serde(rename = "description")]
    pub description: String,
    #[serde(rename = "command")]
    pub command: String,
    #[serde(rename = "prompt")]
    pub prompt: String,
}
impl BuiltInMode {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
