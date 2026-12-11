use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailMessage {
    #[serde(rename = "id")]
    pub id: String,
    #[serde(rename = "from")]
    pub from: String,
    #[serde(rename = "to")]
    pub to: String,
    #[serde(rename = "subject")]
    pub subject: String,
    #[serde(rename = "date")]
    pub date: String,
    #[serde(rename = "body")]
    pub body: String,
    #[serde(rename = "truncated")]
    pub truncated: bool,
    #[serde(rename = "inInbox")]
    pub in_inbox: bool,
    #[serde(rename = "archived")]
    pub archived: bool,
    #[serde(rename = "inSpam")]
    pub in_spam: bool,
}
impl MailMessage {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
