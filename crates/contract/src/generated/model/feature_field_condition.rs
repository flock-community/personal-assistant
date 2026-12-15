use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FeatureFieldCondition {
    #[serde(rename = "key")]
    pub key: String,
    #[serde(rename = "values")]
    pub values: Vec<String>,
}
impl FeatureFieldCondition {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
