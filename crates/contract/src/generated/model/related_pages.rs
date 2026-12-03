use super::super::wirespec::*;
use regex;
use super::related_page::RelatedPage;
use super::mail_sender::MailSender;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct RelatedPages {
    #[serde(rename = "pages")]
    pub pages: Vec<RelatedPage>,
    #[serde(rename = "sender")]
    pub sender: MailSender,
}
impl RelatedPages {
    pub fn validate(&self) -> Vec<String> {
        return vec![self.pages.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("pages[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>().as_slice(), self.sender.validate().iter().map(|e| format!("sender.{}", e)).collect::<Vec<_>>().as_slice()].concat();
    }
}
