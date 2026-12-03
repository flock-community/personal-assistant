use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FeatureSwitch {
    #[serde(rename = "on")]
    pub on: bool,
    #[serde(rename = "confirmed")]
    pub confirmed: Option<bool>,
}
impl FeatureSwitch {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
