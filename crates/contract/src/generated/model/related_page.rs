use super::super::wirespec::*;
use regex;
use super::related_reason::RelatedReason;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct RelatedPage {
    #[serde(rename = "title")]
    pub title: String,
    #[serde(rename = "kind")]
    pub kind: String,
    #[serde(rename = "reason")]
    pub reason: RelatedReason,
}
impl RelatedPage {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
