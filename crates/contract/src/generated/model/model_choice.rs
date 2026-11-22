use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ModelChoice {
    #[serde(rename = "name")]
    pub name: String,
}
impl ModelChoice {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
