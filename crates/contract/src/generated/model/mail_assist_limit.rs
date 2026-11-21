use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailAssistLimit {
    #[serde(rename = "cap")]
    pub cap: Option<i64>,
    #[serde(rename = "ttlDays")]
    pub ttl_days: Option<i64>,
}
impl MailAssistLimit {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
