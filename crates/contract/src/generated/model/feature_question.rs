use super::super::wirespec::*;
use regex;
use super::feature_field_option::FeatureFieldOption;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FeatureQuestion {
    #[serde(rename = "key")]
    pub key: String,
    #[serde(rename = "text")]
    pub text: String,
    #[serde(rename = "options")]
    pub options: Vec<FeatureFieldOption>,
}
impl FeatureQuestion {
    pub fn validate(&self) -> Vec<String> {
        return self.options.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("options[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>();
    }
}
