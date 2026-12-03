use super::super::wirespec::*;
use regex;
use super::notebook_page::NotebookPage;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Notebook {
    #[serde(rename = "markdown")]
    pub markdown: String,
    #[serde(rename = "pages")]
    pub pages: Vec<NotebookPage>,
}
impl Notebook {
    pub fn validate(&self) -> Vec<String> {
        return self.pages.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("pages[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>();
    }
}
