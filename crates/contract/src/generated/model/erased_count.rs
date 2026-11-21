use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ErasedCount {
    #[serde(rename = "erased")]
    pub erased: i64,
}
impl ErasedCount {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
