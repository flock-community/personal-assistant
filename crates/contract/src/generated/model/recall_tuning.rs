use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct RecallTuning {
    #[serde(rename = "limit")]
    pub limit: Option<i64>,
    #[serde(rename = "minScore")]
    pub min_score: Option<f64>,
    #[serde(rename = "maxDistance")]
    pub max_distance: Option<f64>,
    #[serde(rename = "windowTurns")]
    pub window_turns: Option<i64>,
}
impl RecallTuning {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
