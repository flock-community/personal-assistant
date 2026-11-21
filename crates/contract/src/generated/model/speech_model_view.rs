use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SpeechModelView {
    #[serde(rename = "name")]
    pub name: String,
    #[serde(rename = "label")]
    pub label: String,
    #[serde(rename = "bytes")]
    pub bytes: i64,
    #[serde(rename = "note")]
    pub note: String,
    #[serde(rename = "installed")]
    pub installed: bool,
}
impl SpeechModelView {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
