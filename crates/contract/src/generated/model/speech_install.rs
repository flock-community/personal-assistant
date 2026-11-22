use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SpeechInstall {
    #[serde(rename = "state")]
    pub state: String,
    #[serde(rename = "model")]
    pub model: Option<String>,
    #[serde(rename = "doneBytes")]
    pub done_bytes: Option<i64>,
    #[serde(rename = "totalBytes")]
    pub total_bytes: Option<i64>,
    #[serde(rename = "problem")]
    pub problem: Option<String>,
}
impl SpeechInstall {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
