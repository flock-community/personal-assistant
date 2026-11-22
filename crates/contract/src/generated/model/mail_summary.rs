use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailSummary {
    #[serde(rename = "id")]
    pub id: String,
    #[serde(rename = "from")]
    pub from: String,
    #[serde(rename = "subject")]
    pub subject: String,
    #[serde(rename = "date")]
    pub date: String,
    #[serde(rename = "snippet")]
    pub snippet: String,
}
impl MailSummary {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
