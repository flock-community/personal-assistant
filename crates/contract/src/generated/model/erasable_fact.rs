use super::super::wirespec::*;
use regex;
use super::provenance::Provenance;
use super::instant::Instant;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ErasableFact {
    #[serde(rename = "factId")]
    pub fact_id: String,
    #[serde(rename = "statement")]
    pub statement: String,
    #[serde(rename = "provenance")]
    pub provenance: Provenance,
    #[serde(rename = "validFrom")]
    pub valid_from: Instant,
    #[serde(rename = "validTo")]
    pub valid_to: Option<Instant>,
}
impl ErasableFact {
    pub fn validate(&self) -> Vec<String> {
        return vec![if !self.valid_from.validate() { vec![String::from("validFrom")] } else { Vec::<String>::new() }.as_slice(), self.valid_to.as_ref().map(|it| if !it.validate() { vec![String::from("validTo")] } else { Vec::<String>::new() }).unwrap_or(Vec::<String>::new()).as_slice()].concat();
    }
}
