use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SecretStatus {
    #[serde(rename = "name")]
    pub name: String,
    #[serde(rename = "source")]
    pub source: String,
    #[serde(rename = "set")]
    pub set: bool,
}
impl SecretStatus {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
