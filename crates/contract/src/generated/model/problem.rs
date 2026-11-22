use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Problem {
    #[serde(rename = "code")]
    pub code: String,
    #[serde(rename = "description")]
    pub description: Option<String>,
}
impl Problem {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
