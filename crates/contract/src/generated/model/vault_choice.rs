use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct VaultChoice {
    #[serde(rename = "path")]
    pub path: String,
    #[serde(rename = "writableFolder")]
    pub writable_folder: Option<String>,
}
impl VaultChoice {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
