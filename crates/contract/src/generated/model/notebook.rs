use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Notebook {
    #[serde(rename = "markdown")]
    pub markdown: String,
}
impl Notebook {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
