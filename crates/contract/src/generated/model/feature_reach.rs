use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FeatureReach {
    #[serde(rename = "kind")]
    pub kind: String,
    #[serde(rename = "text")]
    pub text: String,
}
impl FeatureReach {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
