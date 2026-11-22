use super::super::wirespec::*;
use regex;
use super::instant::Instant;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct RecalledFact {
    #[serde(rename = "validFrom")]
    pub valid_from: Instant,
    #[serde(rename = "statement")]
    pub statement: String,
}
impl RecalledFact {
    pub fn validate(&self) -> Vec<String> {
        return if !self.valid_from.validate() { vec![String::from("validFrom")] } else { Vec::<String>::new() };
    }
}
