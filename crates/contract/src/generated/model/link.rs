use super::super::wirespec::*;
use regex;
use super::link_kind::LinkKind;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Link {
    #[serde(rename = "kind")]
    pub kind: LinkKind,
    #[serde(rename = "id")]
    pub id: String,
    #[serde(rename = "title")]
    pub title: String,
}
impl Link {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
