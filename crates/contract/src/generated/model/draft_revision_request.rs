use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct DraftRevisionRequest {
    #[serde(rename = "current")]
    pub current: Option<String>,
    #[serde(rename = "instruction")]
    pub instruction: Option<String>,
}
impl DraftRevisionRequest {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
