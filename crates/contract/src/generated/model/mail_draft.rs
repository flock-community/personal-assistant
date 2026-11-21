use super::super::wirespec::*;
use regex;
use super::instant::Instant;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailDraft {
    #[serde(rename = "body")]
    pub body: String,
    #[serde(rename = "keptUntil")]
    pub kept_until: Instant,
}
impl MailDraft {
    pub fn validate(&self) -> Vec<String> {
        return if !self.kept_until.validate() { vec![String::from("keptUntil")] } else { Vec::<String>::new() };
    }
}
