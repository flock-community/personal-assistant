use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FeatureMenuItem {
    #[serde(rename = "view")]
    pub view: String,
    #[serde(rename = "label")]
    pub label: String,
    #[serde(rename = "icon")]
    pub icon: String,
}
impl FeatureMenuItem {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
