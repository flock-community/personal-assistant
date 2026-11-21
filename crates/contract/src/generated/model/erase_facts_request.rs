use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct EraseFactsRequest {
    #[serde(rename = "factIds")]
    pub fact_ids: Vec<String>,
}
impl EraseFactsRequest {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
