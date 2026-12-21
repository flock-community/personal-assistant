use super::super::wirespec::*;
use regex;
use super::ordinal::Ordinal;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Position {
    #[serde(rename = "position")]
    pub position: Ordinal,
}
impl Position {
    pub fn validate(&self) -> Vec<String> {
        return if !self.position.validate() { vec![String::from("position")] } else { Vec::<String>::new() };
    }
}
