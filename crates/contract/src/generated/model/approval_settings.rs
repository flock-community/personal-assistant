use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ApprovalSettings {
    #[serde(rename = "autoMode")]
    pub auto_mode: Option<bool>,
}
impl ApprovalSettings {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
