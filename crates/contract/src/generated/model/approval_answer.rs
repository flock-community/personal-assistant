use super::super::wirespec::*;
use regex;
use super::approval_choice::ApprovalChoice;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ApprovalAnswer {
    #[serde(rename = "choice")]
    pub choice: ApprovalChoice,
    #[serde(rename = "reason")]
    pub reason: Option<String>,
    #[serde(rename = "arguments")]
    pub arguments: Option<String>,
}
impl ApprovalAnswer {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
