use super::super::wirespec::*;
use regex;
use super::instant::Instant;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct RoundBrief {
    #[serde(rename = "writtenAt")]
    pub written_at: Instant,
    #[serde(rename = "text")]
    pub text: String,
    #[serde(rename = "fromMail")]
    pub from_mail: bool,
    #[serde(rename = "current")]
    pub current: bool,
}
impl RoundBrief {
    pub fn validate(&self) -> Vec<String> {
        return if !self.written_at.validate() { vec![String::from("writtenAt")] } else { Vec::<String>::new() };
    }
}
