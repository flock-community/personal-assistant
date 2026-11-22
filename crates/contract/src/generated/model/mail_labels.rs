use super::super::wirespec::*;
use regex;
use super::mail_label::MailLabel;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailLabels {
    #[serde(rename = "configured")]
    pub configured: bool,
    #[serde(rename = "labels")]
    pub labels: Vec<MailLabel>,
}
impl MailLabels {
    pub fn validate(&self) -> Vec<String> {
        return self.labels.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("labels[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>();
    }
}
