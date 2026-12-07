use super::super::wirespec::*;
use regex;
use super::mail_run_close::MailRunClose;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailRunCloseRequest {
    #[serde(rename = "closed")]
    pub closed: MailRunClose,
}
impl MailRunCloseRequest {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
