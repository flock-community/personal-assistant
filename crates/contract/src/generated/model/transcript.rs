use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Transcript {
    #[serde(rename = "text")]
    pub text: String,
}
impl Transcript {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
