use super::super::wirespec::*;
use regex;
use super::instant::Instant;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MemoryShortfall {
    #[serde(rename = "model")]
    pub model: String,
    #[serde(rename = "modelGb")]
    pub model_gb: Option<f64>,
    #[serde(rename = "ceilingGb")]
    pub ceiling_gb: Option<f64>,
    #[serde(rename = "fits")]
    pub fits: Vec<String>,
    #[serde(rename = "sizeUnknown")]
    pub size_unknown: Vec<String>,
    #[serde(rename = "at")]
    pub at: Instant,
}
impl MemoryShortfall {
    pub fn validate(&self) -> Vec<String> {
        return if !self.at.validate() { vec![String::from("at")] } else { Vec::<String>::new() };
    }
}
