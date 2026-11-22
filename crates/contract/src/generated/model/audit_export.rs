use super::super::wirespec::*;
use regex;
use super::audit_page::AuditPage;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct AuditExport {
    #[serde(rename = "pages")]
    pub pages: Vec<AuditPage>,
}
impl AuditExport {
    pub fn validate(&self) -> Vec<String> {
        return self.pages.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("pages[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>();
    }
}
