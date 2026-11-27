use super::super::wirespec::*;
use regex;
use super::approval_id::ApprovalId;
use super::approval_origin::ApprovalOrigin;
use super::instant::Instant;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct StandingApproval {
    #[serde(rename = "standingId")]
    pub standing_id: ApprovalId,
    #[serde(rename = "connector")]
    pub connector: String,
    #[serde(rename = "tool")]
    pub tool: String,
    #[serde(rename = "origin")]
    pub origin: ApprovalOrigin,
    #[serde(rename = "grantedAt")]
    pub granted_at: Instant,
}
impl StandingApproval {
    pub fn validate(&self) -> Vec<String> {
        return vec![if !self.standing_id.validate() { vec![String::from("standingId")] } else { Vec::<String>::new() }.as_slice(), if !self.granted_at.validate() { vec![String::from("grantedAt")] } else { Vec::<String>::new() }.as_slice()].concat();
    }
}
