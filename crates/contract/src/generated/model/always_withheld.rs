use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum AlwaysWithheld {
    #[default]
    FLAGGED,
    UNCHECKED,
    NEVER,
}
impl Enum for AlwaysWithheld {
    fn label(&self) -> &str {
        match self {
            AlwaysWithheld::FLAGGED => "FLAGGED",
            AlwaysWithheld::UNCHECKED => "UNCHECKED",
            AlwaysWithheld::NEVER => "NEVER",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "FLAGGED" => Some(AlwaysWithheld::FLAGGED),
            "UNCHECKED" => Some(AlwaysWithheld::UNCHECKED),
            "NEVER" => Some(AlwaysWithheld::NEVER),
            _ => None,
        }
    }
}
impl std::fmt::Display for AlwaysWithheld {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for AlwaysWithheld {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown AlwaysWithheld: {}", s))
    }
}
impl serde::Serialize for AlwaysWithheld {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for AlwaysWithheld {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
