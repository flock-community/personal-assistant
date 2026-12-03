use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ModeInput {
    #[serde(rename = "id")]
    pub id: String,
    #[serde(rename = "name")]
    pub name: String,
    #[serde(rename = "symbol")]
    pub symbol: String,
    #[serde(rename = "description")]
    pub description: Option<String>,
    #[serde(rename = "command")]
    pub command: String,
    #[serde(rename = "prompt")]
    pub prompt: String,
    #[serde(rename = "retired")]
    pub retired: Option<bool>,
}
impl ModeInput {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
