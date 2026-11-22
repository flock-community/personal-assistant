use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailVerdictView {
    #[serde(rename = "spamOrPhishing")]
    pub spam_or_phishing: bool,
    #[serde(rename = "assistantInstructions")]
    pub assistant_instructions: bool,
    #[serde(rename = "auth")]
    pub auth: String,
    #[serde(rename = "authDomain")]
    pub auth_domain: Option<String>,
    #[serde(rename = "reason")]
    pub reason: String,
}
impl MailVerdictView {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
