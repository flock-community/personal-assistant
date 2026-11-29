use super::super::wirespec::*;
use regex;
use super::approval_choice::ApprovalChoice;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailActAnswer {
    #[serde(rename = "choice")]
    pub choice: Option<ApprovalChoice>,
}
impl MailActAnswer {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
