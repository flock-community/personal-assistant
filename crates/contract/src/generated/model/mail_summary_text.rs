use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailSummaryText {
    #[serde(rename = "summary")]
    pub summary: String,
}
impl MailSummaryText {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
