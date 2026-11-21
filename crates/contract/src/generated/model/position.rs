use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Position {
    #[serde(rename = "position")]
    pub position: i64,
}
impl Position {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
