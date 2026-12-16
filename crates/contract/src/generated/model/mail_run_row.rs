use super::super::wirespec::*;
use regex;
use super::mail_run_row_state::MailRunRowState;
use super::mail_proposal::MailProposal;
use super::mail_proposal_act::MailProposalAct;
use super::mail_assist_failure_cause::MailAssistFailureCause;
use super::mail_run_row_closed::MailRunRowClosed;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailRunRow {
    #[serde(rename = "mailId")]
    pub mail_id: String,
    #[serde(rename = "runId")]
    pub run_id: i64,
    #[serde(rename = "from")]
    pub from: String,
    #[serde(rename = "subject")]
    pub subject: String,
    #[serde(rename = "date")]
    pub date: String,
    #[serde(rename = "found")]
    pub found: bool,
    #[serde(rename = "state")]
    pub state: MailRunRowState,
    #[serde(rename = "proposals")]
    pub proposals: Vec<MailProposal>,
    #[serde(rename = "applied")]
    pub applied: Vec<MailProposalAct>,
    #[serde(rename = "spam")]
    pub spam: bool,
    #[serde(rename = "failure")]
    pub failure: Option<MailAssistFailureCause>,
    #[serde(rename = "closed")]
    pub closed: Option<MailRunRowClosed>,
    #[serde(rename = "informNote")]
    pub inform_note: Option<String>,
}
impl MailRunRow {
    pub fn validate(&self) -> Vec<String> {
        return self.proposals.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("proposals[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>();
    }
}
