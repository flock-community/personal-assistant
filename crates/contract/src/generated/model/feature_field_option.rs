use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FeatureFieldOption {
    #[serde(rename = "value")]
    pub value: String,
    #[serde(rename = "label")]
    pub label: String,
    #[serde(rename = "meta")]
    pub meta: Option<String>,
    #[serde(rename = "note")]
    pub note: Option<String>,
}
impl FeatureFieldOption {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
