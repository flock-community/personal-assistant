use super::super::wirespec::*;
use regex;
use super::vault_source::VaultSource;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct VaultSetting {
    #[serde(rename = "path")]
    pub path: Option<String>,
    #[serde(rename = "writableFolder")]
    pub writable_folder: String,
    #[serde(rename = "source")]
    pub source: VaultSource,
    #[serde(rename = "available")]
    pub available: bool,
}
impl VaultSetting {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
