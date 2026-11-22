use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum VaultSource {
    #[default]
    SAVED,
    CONFIGURATION,
    NONE,
}
impl Enum for VaultSource {
    fn label(&self) -> &str {
        match self {
            VaultSource::SAVED => "SAVED",
            VaultSource::CONFIGURATION => "CONFIGURATION",
            VaultSource::NONE => "NONE",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "SAVED" => Some(VaultSource::SAVED),
            "CONFIGURATION" => Some(VaultSource::CONFIGURATION),
            "NONE" => Some(VaultSource::NONE),
            _ => None,
        }
    }
}
impl std::fmt::Display for VaultSource {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for VaultSource {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown VaultSource: {}", s))
    }
}
impl serde::Serialize for VaultSource {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for VaultSource {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
