use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SyncToken {
    #[serde(rename = "token")]
    pub token: String,
}
impl SyncToken {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
