use super::super::wirespec::*;
use regex;
use super::mail_summary::MailSummary;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailList {
    #[serde(rename = "configured")]
    pub configured: bool,
    #[serde(rename = "messages")]
    pub messages: Vec<MailSummary>,
    #[serde(rename = "next")]
    pub next: Option<String>,
    #[serde(rename = "capped")]
    pub capped: bool,
}
impl MailList {
    pub fn validate(&self) -> Vec<String> {
        return self.messages.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("messages[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>();
    }
}
