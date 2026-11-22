use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct PlaceSettings {
    #[serde(rename = "location")]
    pub location: Option<String>,
    #[serde(rename = "zone")]
    pub zone: Option<String>,
}
impl PlaceSettings {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
