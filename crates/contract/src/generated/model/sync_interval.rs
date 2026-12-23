use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct SyncInterval {
    pub value: i64,
}
impl SyncInterval {
    pub fn validate(&self) -> bool {
        return 1 <= self.value && self.value <= 1440;
    }
}
impl std::fmt::Display for SyncInterval {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.value)
    }
}
impl std::str::FromStr for SyncInterval {
    type Err = <i64 as std::str::FromStr>::Err;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.parse().map(|value| SyncInterval { value })
    }
}
