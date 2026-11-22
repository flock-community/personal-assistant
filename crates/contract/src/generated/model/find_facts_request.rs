use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FindFactsRequest {
    #[serde(rename = "request")]
    pub request: String,
}
impl FindFactsRequest {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
