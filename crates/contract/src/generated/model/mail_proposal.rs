use super::super::wirespec::*;
use regex;
use super::mail_proposal_act::MailProposalAct;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailProposal {
    #[serde(rename = "act")]
    pub act: MailProposalAct,
    #[serde(rename = "reason")]
    pub reason: String,
    #[serde(rename = "title")]
    pub title: Option<String>,
    #[serde(rename = "due")]
    pub due: Option<String>,
    #[serde(rename = "link")]
    pub link: Option<String>,
    #[serde(rename = "draft")]
    pub draft: Option<String>,
    #[serde(rename = "note")]
    pub note: Option<String>,
    #[serde(rename = "text")]
    pub text: Option<String>,
}
impl MailProposal {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
