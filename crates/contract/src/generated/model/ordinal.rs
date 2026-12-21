use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Ordinal {
    pub value: i64,
}
impl Ordinal {
    pub fn validate(&self) -> bool {
        return 0 <= self.value;
    }
}
impl std::fmt::Display for Ordinal {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.value)
    }
}
impl std::str::FromStr for Ordinal {
    type Err = <i64 as std::str::FromStr>::Err;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.parse().map(|value| Ordinal { value })
    }
}
