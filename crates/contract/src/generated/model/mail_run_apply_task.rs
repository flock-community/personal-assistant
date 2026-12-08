use super::super::wirespec::*;
use regex;
use super::mail_proposal_act::MailProposalAct;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailRunApplyTask {
    #[serde(rename = "act")]
    pub act: MailProposalAct,
    #[serde(rename = "title")]
    pub title: String,
    #[serde(rename = "due")]
    pub due: Option<String>,
}
impl MailRunApplyTask {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
