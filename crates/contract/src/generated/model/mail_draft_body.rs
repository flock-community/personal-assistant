use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailDraftBody {
    #[serde(rename = "body")]
    pub body: String,
}
impl MailDraftBody {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
