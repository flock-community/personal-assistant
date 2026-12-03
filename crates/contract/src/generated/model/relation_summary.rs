use super::super::wirespec::*;
use regex;
use super::relation_link::RelationLink;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct RelationSummary {
    #[serde(rename = "relationId")]
    pub relation_id: String,
    #[serde(rename = "name")]
    pub name: String,
    #[serde(rename = "facts")]
    pub facts: i64,
    #[serde(rename = "links")]
    pub links: Vec<RelationLink>,
    #[serde(rename = "addresses")]
    pub addresses: Vec<String>,
    #[serde(rename = "mailQuery")]
    pub mail_query: Option<String>,
}
impl RelationSummary {
    pub fn validate(&self) -> Vec<String> {
        return self.links.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("links[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>();
    }
}
