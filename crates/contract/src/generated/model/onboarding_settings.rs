use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct OnboardingSettings {
    #[serde(rename = "userMessages")]
    pub user_messages: Option<i64>,
    #[serde(rename = "minutes")]
    pub minutes: Option<i64>,
}
impl OnboardingSettings {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
