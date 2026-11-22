use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct EraseEverythingRequest {
    #[serde(rename = "confirmation")]
    pub confirmation: String,
    #[serde(rename = "vaultNotes")]
    pub vault_notes: Option<bool>,
}
impl EraseEverythingRequest {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
