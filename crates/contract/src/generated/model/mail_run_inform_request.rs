use super::super::wirespec::*;
use regex;
use super::approval_choice::ApprovalChoice;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailRunInformRequest {
    #[serde(rename = "note")]
    pub note: String,
    #[serde(rename = "text")]
    pub text: String,
    #[serde(rename = "choice")]
    pub choice: Option<ApprovalChoice>,
}
impl MailRunInformRequest {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
