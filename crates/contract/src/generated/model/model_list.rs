use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ModelList {
    #[serde(rename = "current")]
    pub current: Option<String>,
    #[serde(rename = "available")]
    pub available: Vec<String>,
}
impl ModelList {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
