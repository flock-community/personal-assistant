use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailSender {
    #[serde(rename = "address")]
    pub address: Option<String>,
    #[serde(rename = "relationId")]
    pub relation_id: Option<String>,
    #[serde(rename = "name")]
    pub name: Option<String>,
    #[serde(rename = "unconfirmed")]
    pub unconfirmed: bool,
}
impl MailSender {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
