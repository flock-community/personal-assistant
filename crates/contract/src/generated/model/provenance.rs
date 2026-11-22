use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Provenance {
    #[default]
    ASSERTED,
    INFERRED,
    CONFIRMED,
}
impl Enum for Provenance {
    fn label(&self) -> &str {
        match self {
            Provenance::ASSERTED => "ASSERTED",
            Provenance::INFERRED => "INFERRED",
            Provenance::CONFIRMED => "CONFIRMED",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "ASSERTED" => Some(Provenance::ASSERTED),
            "INFERRED" => Some(Provenance::INFERRED),
            "CONFIRMED" => Some(Provenance::CONFIRMED),
            _ => None,
        }
    }
}
impl std::fmt::Display for Provenance {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for Provenance {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown Provenance: {}", s))
    }
}
impl serde::Serialize for Provenance {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for Provenance {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
