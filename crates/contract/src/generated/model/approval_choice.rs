use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum ApprovalChoice {
    #[default]
    ONCE,
    SESSION,
    ALWAYS,
    DENY,
}
impl Enum for ApprovalChoice {
    fn label(&self) -> &str {
        match self {
            ApprovalChoice::ONCE => "ONCE",
            ApprovalChoice::SESSION => "SESSION",
            ApprovalChoice::ALWAYS => "ALWAYS",
            ApprovalChoice::DENY => "DENY",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "ONCE" => Some(ApprovalChoice::ONCE),
            "SESSION" => Some(ApprovalChoice::SESSION),
            "ALWAYS" => Some(ApprovalChoice::ALWAYS),
            "DENY" => Some(ApprovalChoice::DENY),
            _ => None,
        }
    }
}
impl std::fmt::Display for ApprovalChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for ApprovalChoice {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown ApprovalChoice: {}", s))
    }
}
impl serde::Serialize for ApprovalChoice {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for ApprovalChoice {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
