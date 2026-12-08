use super::super::wirespec::*;
use regex;
use super::mail_run_apply_task::MailRunApplyTask;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailRunApplyRequest {
    #[serde(rename = "tasks")]
    pub tasks: Vec<MailRunApplyTask>,
}
impl MailRunApplyRequest {
    pub fn validate(&self) -> Vec<String> {
        return self.tasks.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("tasks[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>();
    }
}
