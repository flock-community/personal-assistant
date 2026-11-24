use super::super::wirespec::*;
use regex;
use super::feature_field_input::FeatureFieldInput;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FeatureSettings {
    #[serde(rename = "values")]
    pub values: Vec<FeatureFieldInput>,
}
impl FeatureSettings {
    pub fn validate(&self) -> Vec<String> {
        return self.values.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("values[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>();
    }
}
