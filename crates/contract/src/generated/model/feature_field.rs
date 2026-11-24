use super::super::wirespec::*;
use regex;
use super::feature_field_kind::FeatureFieldKind;
use super::feature_field_option::FeatureFieldOption;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FeatureField {
    #[serde(rename = "key")]
    pub key: String,
    #[serde(rename = "label")]
    pub label: String,
    #[serde(rename = "kind")]
    pub kind: FeatureFieldKind,
    #[serde(rename = "value")]
    pub value: Option<String>,
    #[serde(rename = "values")]
    pub values: Vec<String>,
    #[serde(rename = "options")]
    pub options: Vec<FeatureFieldOption>,
    #[serde(rename = "min")]
    pub min: Option<i64>,
    #[serde(rename = "max")]
    pub max: Option<i64>,
    #[serde(rename = "unit")]
    pub unit: Option<String>,
    #[serde(rename = "secretSource")]
    pub secret_source: Option<String>,
    #[serde(rename = "note")]
    pub note: Option<String>,
    #[serde(rename = "locked")]
    pub locked: Option<String>,
}
impl FeatureField {
    pub fn validate(&self) -> Vec<String> {
        return self.options.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("options[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>();
    }
}
