use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct NotebookPage {
    #[serde(rename = "title")]
    pub title: String,
    #[serde(rename = "kind")]
    pub kind: String,
    #[serde(rename = "markdown")]
    pub markdown: String,
    #[serde(rename = "mailQuery")]
    pub mail_query: Option<String>,
}
impl NotebookPage {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
