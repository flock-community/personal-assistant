use super::super::wirespec::*;
use regex;
use super::mail_act_status::MailActStatus;
use super::approval_choice::ApprovalChoice;
use super::always_withheld::AlwaysWithheld;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailActOutcome {
    #[serde(rename = "status")]
    pub status: MailActStatus,
    #[serde(rename = "connector")]
    pub connector: String,
    #[serde(rename = "tool")]
    pub tool: String,
    #[serde(rename = "arguments")]
    pub arguments: String,
    #[serde(rename = "offered")]
    pub offered: Vec<ApprovalChoice>,
    #[serde(rename = "alwaysWithheld")]
    pub always_withheld: Option<AlwaysWithheld>,
}
impl MailActOutcome {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
