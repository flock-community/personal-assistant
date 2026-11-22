use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum RoundOutcome {
    #[default]
    BRIEFED,
    NOTHING,
    UNCHANGED,
    YIELDED,
    EXPIRED,
    FAILED,
}
impl Enum for RoundOutcome {
    fn label(&self) -> &str {
        match self {
            RoundOutcome::BRIEFED => "BRIEFED",
            RoundOutcome::NOTHING => "NOTHING",
            RoundOutcome::UNCHANGED => "UNCHANGED",
            RoundOutcome::YIELDED => "YIELDED",
            RoundOutcome::EXPIRED => "EXPIRED",
            RoundOutcome::FAILED => "FAILED",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "BRIEFED" => Some(RoundOutcome::BRIEFED),
            "NOTHING" => Some(RoundOutcome::NOTHING),
            "UNCHANGED" => Some(RoundOutcome::UNCHANGED),
            "YIELDED" => Some(RoundOutcome::YIELDED),
            "EXPIRED" => Some(RoundOutcome::EXPIRED),
            "FAILED" => Some(RoundOutcome::FAILED),
            _ => None,
        }
    }
}
impl std::fmt::Display for RoundOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for RoundOutcome {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown RoundOutcome: {}", s))
    }
}
impl serde::Serialize for RoundOutcome {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for RoundOutcome {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
