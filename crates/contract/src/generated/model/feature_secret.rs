use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FeatureSecret {
    #[serde(rename = "value")]
    pub value: String,
}
impl FeatureSecret {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
