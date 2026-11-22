use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ErasedEverything {
    #[serde(rename = "sessions")]
    pub sessions: i64,
    #[serde(rename = "messages")]
    pub messages: i64,
    #[serde(rename = "facts")]
    pub facts: i64,
    #[serde(rename = "relations")]
    pub relations: i64,
    #[serde(rename = "disclosures")]
    pub disclosures: i64,
    #[serde(rename = "notebookFiles")]
    pub notebook_files: i64,
    #[serde(rename = "vaultNotes")]
    pub vault_notes: i64,
    #[serde(rename = "vaultNotesKept")]
    pub vault_notes_kept: i64,
}
impl ErasedEverything {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
