use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailInboxRunSettings {
    #[serde(rename = "enabled")]
    pub enabled: Option<bool>,
    #[serde(rename = "maxMails")]
    pub max_mails: Option<i64>,
    #[serde(rename = "hours")]
    pub hours: Option<String>,
    #[serde(rename = "useNotes")]
    pub use_notes: Option<bool>,
}
impl MailInboxRunSettings {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
