use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FeatureActionRequest {
    #[serde(rename = "argument")]
    pub argument: Option<String>,
}
impl FeatureActionRequest {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
