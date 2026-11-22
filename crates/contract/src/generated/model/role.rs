use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Role {
    #[default]
    USER,
    ASSISTANT,
}
impl Enum for Role {
    fn label(&self) -> &str {
        match self {
            Role::USER => "USER",
            Role::ASSISTANT => "ASSISTANT",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "USER" => Some(Role::USER),
            "ASSISTANT" => Some(Role::ASSISTANT),
            _ => None,
        }
    }
}
impl std::fmt::Display for Role {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for Role {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown Role: {}", s))
    }
}
impl serde::Serialize for Role {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for Role {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
