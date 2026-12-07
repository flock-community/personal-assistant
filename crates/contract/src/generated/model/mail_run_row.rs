use super::super::wirespec::*;
use regex;
use super::mail_run_row_state::MailRunRowState;
use super::mail_proposal::MailProposal;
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
    #[serde(rename = "proposal")]
    pub proposal: Option<MailProposal>,
    #[serde(rename = "spam")]
    pub spam: bool,
    #[serde(rename = "failure")]
    pub failure: Option<MailAssistFailureCause>,
    #[serde(rename = "closed")]
    pub closed: Option<MailRunRowClosed>,
}
impl MailRunRow {
    pub fn validate(&self) -> Vec<String> {
        return self.proposal.as_ref().map(|it| it.validate().iter().map(|e| format!("proposal.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new());
    }
}
