use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FeatureFieldInput {
    #[serde(rename = "key")]
    pub key: String,
    #[serde(rename = "value")]
    pub value: Option<String>,
    #[serde(rename = "values")]
    pub values: Option<Vec<String>>,
}
impl FeatureFieldInput {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
