use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct DraftRevision {
    #[serde(rename = "body")]
    pub body: String,
}
impl DraftRevision {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
