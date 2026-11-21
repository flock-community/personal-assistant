use super::super::wirespec::*;
use regex;
use super::built_in_mode::BuiltInMode;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ModeDefinition {
    #[serde(rename = "id")]
    pub id: String,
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
    #[serde(rename = "retired")]
    pub retired: bool,
    #[serde(rename = "builtIn")]
    pub built_in: Option<BuiltInMode>,
}
impl ModeDefinition {
    pub fn validate(&self) -> Vec<String> {
        return self.built_in.as_ref().map(|it| it.validate().iter().map(|e| format!("builtIn.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new());
    }
}
