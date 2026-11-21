use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SessionMail {
    #[serde(rename = "mailId")]
    pub mail_id: Option<String>,
}
impl SessionMail {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
