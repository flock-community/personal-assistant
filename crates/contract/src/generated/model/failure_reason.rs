use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum FailureReason {
    #[default]
    OUTOFMEMORY,
    CANCELLED,
    OTHER,
}
impl Enum for FailureReason {
    fn label(&self) -> &str {
        match self {
            FailureReason::OUTOFMEMORY => "OUT_OF_MEMORY",
            FailureReason::CANCELLED => "CANCELLED",
            FailureReason::OTHER => "OTHER",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "OUT_OF_MEMORY" => Some(FailureReason::OUTOFMEMORY),
            "CANCELLED" => Some(FailureReason::CANCELLED),
            "OTHER" => Some(FailureReason::OTHER),
            _ => None,
        }
    }
}
impl std::fmt::Display for FailureReason {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for FailureReason {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown FailureReason: {}", s))
    }
}
impl serde::Serialize for FailureReason {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for FailureReason {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
