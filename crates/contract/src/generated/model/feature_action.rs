use super::super::wirespec::*;
use regex;
use super::feature_action_place::FeatureActionPlace;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FeatureAction {
    #[serde(rename = "id")]
    pub id: String,
    #[serde(rename = "argument")]
    pub argument: Option<String>,
    #[serde(rename = "label")]
    pub label: String,
    #[serde(rename = "note")]
    pub note: Option<String>,
    #[serde(rename = "place")]
    pub place: FeatureActionPlace,
    #[serde(rename = "primary")]
    pub primary: bool,
    #[serde(rename = "enabled")]
    pub enabled: bool,
    #[serde(rename = "confirm")]
    pub confirm: Option<String>,
    #[serde(rename = "section")]
    pub section: Option<String>,
}
impl FeatureAction {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
