use super::super::wirespec::*;
use regex;
use super::mail_verdict_view::MailVerdictView;
use super::mail_draft::MailDraft;
use super::mail_proposal::MailProposal;
use super::mail_assist_failure::MailAssistFailure;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailAssist {
    #[serde(rename = "summary")]
    pub summary: Option<String>,
    #[serde(rename = "verdict")]
    pub verdict: Option<MailVerdictView>,
    #[serde(rename = "draft")]
    pub draft: Option<MailDraft>,
    #[serde(rename = "proposal")]
    pub proposal: Option<MailProposal>,
    #[serde(rename = "summaryFailure")]
    pub summary_failure: Option<MailAssistFailure>,
    #[serde(rename = "verdictFailure")]
    pub verdict_failure: Option<MailAssistFailure>,
}
impl MailAssist {
    pub fn validate(&self) -> Vec<String> {
        return vec![self.verdict.as_ref().map(|it| it.validate().iter().map(|e| format!("verdict.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.draft.as_ref().map(|it| it.validate().iter().map(|e| format!("draft.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.proposal.as_ref().map(|it| it.validate().iter().map(|e| format!("proposal.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.summary_failure.as_ref().map(|it| it.validate().iter().map(|e| format!("summaryFailure.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.verdict_failure.as_ref().map(|it| it.validate().iter().map(|e| format!("verdictFailure.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice()].concat();
    }
}
