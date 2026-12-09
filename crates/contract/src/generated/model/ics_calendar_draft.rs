use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct IcsCalendarDraft {
    #[serde(rename = "name")]
    pub name: String,
    #[serde(rename = "address")]
    pub address: String,
}
impl IcsCalendarDraft {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
