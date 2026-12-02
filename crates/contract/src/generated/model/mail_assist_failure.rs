use super::super::wirespec::*;
use regex;
use super::mail_assist_failure_cause::MailAssistFailureCause;
use super::instant::Instant;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailAssistFailure {
    #[serde(rename = "cause")]
    pub cause: MailAssistFailureCause,
    #[serde(rename = "tries")]
    pub tries: i64,
    #[serde(rename = "failedAt")]
    pub failed_at: Instant,
}
impl MailAssistFailure {
    pub fn validate(&self) -> Vec<String> {
        return if !self.failed_at.validate() { vec![String::from("failedAt")] } else { Vec::<String>::new() };
    }
}
