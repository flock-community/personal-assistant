use super::super::wirespec::*;
use regex;
use super::mail_assist_limit::MailAssistLimit;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailAssistSettings {
    #[serde(rename = "enabled")]
    pub enabled: Option<bool>,
    #[serde(rename = "summary")]
    pub summary: Option<MailAssistLimit>,
    #[serde(rename = "verdict")]
    pub verdict: Option<MailAssistLimit>,
    #[serde(rename = "draft")]
    pub draft: Option<MailAssistLimit>,
    #[serde(rename = "wakeMinutes")]
    pub wake_minutes: Option<i64>,
    #[serde(rename = "sweepEveryHours")]
    pub sweep_every_hours: Option<i64>,
    #[serde(rename = "prefetch")]
    pub prefetch: Option<bool>,
    #[serde(rename = "prefetchEveryHours")]
    pub prefetch_every_hours: Option<i64>,
    #[serde(rename = "prefetchMaxMails")]
    pub prefetch_max_mails: Option<i64>,
    #[serde(rename = "summarizeOnOpen")]
    pub summarize_on_open: Option<bool>,
}
impl MailAssistSettings {
    pub fn validate(&self) -> Vec<String> {
        return vec![self.summary.as_ref().map(|it| it.validate().iter().map(|e| format!("summary.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.verdict.as_ref().map(|it| it.validate().iter().map(|e| format!("verdict.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.draft.as_ref().map(|it| it.validate().iter().map(|e| format!("draft.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice()].concat();
    }
}
