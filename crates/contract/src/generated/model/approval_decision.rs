use super::super::wirespec::*;
use regex;
use super::approval_id::ApprovalId;
use super::approval_status::ApprovalStatus;
use super::approval_choice::ApprovalChoice;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ApprovalDecision {
    #[serde(rename = "approvalId")]
    pub approval_id: ApprovalId,
    #[serde(rename = "status")]
    pub status: ApprovalStatus,
    #[serde(rename = "choice")]
    pub choice: Option<ApprovalChoice>,
    #[serde(rename = "reason")]
    pub reason: Option<String>,
}
impl ApprovalDecision {
    pub fn validate(&self) -> Vec<String> {
        return if !self.approval_id.validate() { vec![String::from("approvalId")] } else { Vec::<String>::new() };
    }
}
