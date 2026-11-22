use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct ClientGroupRef {
    pub value: String,
}
impl ClientGroupRef {
    pub fn validate(&self) -> bool {
        return true;
    }
}
impl std::fmt::Display for ClientGroupRef {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.value)
    }
}
impl std::str::FromStr for ClientGroupRef {
    type Err = <String as std::str::FromStr>::Err;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.parse().map(|value| ClientGroupRef { value })
    }
}
