use super::super::wirespec::*;
use regex;
use super::memory_shortfall::MemoryShortfall;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ModelHealth {
    #[serde(rename = "shortfall")]
    pub shortfall: Option<MemoryShortfall>,
    #[serde(rename = "waiting")]
    pub waiting: i64,
}
impl ModelHealth {
    pub fn validate(&self) -> Vec<String> {
        return self.shortfall.as_ref().map(|it| it.validate().iter().map(|e| format!("shortfall.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new());
    }
}
