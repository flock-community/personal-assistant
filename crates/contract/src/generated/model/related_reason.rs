use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum RelatedReason {
    #[default]
    SENDER,
    TOPIC,
}
impl Enum for RelatedReason {
    fn label(&self) -> &str {
        match self {
            RelatedReason::SENDER => "SENDER",
            RelatedReason::TOPIC => "TOPIC",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "SENDER" => Some(RelatedReason::SENDER),
            "TOPIC" => Some(RelatedReason::TOPIC),
            _ => None,
        }
    }
}
impl std::fmt::Display for RelatedReason {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for RelatedReason {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown RelatedReason: {}", s))
    }
}
impl serde::Serialize for RelatedReason {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for RelatedReason {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
