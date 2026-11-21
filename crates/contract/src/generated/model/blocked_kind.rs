use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum BlockedKind {
    #[default]
    TOOL,
    HOST,
}
impl Enum for BlockedKind {
    fn label(&self) -> &str {
        match self {
            BlockedKind::TOOL => "TOOL",
            BlockedKind::HOST => "HOST",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "TOOL" => Some(BlockedKind::TOOL),
            "HOST" => Some(BlockedKind::HOST),
            _ => None,
        }
    }
}
impl std::fmt::Display for BlockedKind {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for BlockedKind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown BlockedKind: {}", s))
    }
}
impl serde::Serialize for BlockedKind {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for BlockedKind {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
