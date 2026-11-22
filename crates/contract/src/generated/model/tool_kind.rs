use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum ToolKind {
    #[default]
    LOOKUP,
    OUTWARDACT,
}
impl Enum for ToolKind {
    fn label(&self) -> &str {
        match self {
            ToolKind::LOOKUP => "LOOKUP",
            ToolKind::OUTWARDACT => "OUTWARD_ACT",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "LOOKUP" => Some(ToolKind::LOOKUP),
            "OUTWARD_ACT" => Some(ToolKind::OUTWARDACT),
            _ => None,
        }
    }
}
impl std::fmt::Display for ToolKind {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for ToolKind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown ToolKind: {}", s))
    }
}
impl serde::Serialize for ToolKind {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for ToolKind {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
