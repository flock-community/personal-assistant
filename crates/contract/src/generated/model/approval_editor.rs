use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ApprovalEditor {
    #[serde(rename = "data")]
    pub data: String,
}
impl ApprovalEditor {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
