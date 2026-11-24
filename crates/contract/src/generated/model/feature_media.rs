use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FeatureMedia {
    #[serde(rename = "name")]
    pub name: String,
    #[serde(rename = "caption")]
    pub caption: String,
}
impl FeatureMedia {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
