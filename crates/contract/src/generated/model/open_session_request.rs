use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct OpenSessionRequest {
    #[serde(rename = "onboarding")]
    pub onboarding: bool,
}
impl OpenSessionRequest {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
