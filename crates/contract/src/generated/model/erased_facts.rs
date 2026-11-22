use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ErasedFacts {
    #[serde(rename = "erased")]
    pub erased: Vec<String>,
}
impl ErasedFacts {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
