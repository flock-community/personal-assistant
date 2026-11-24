use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum FeatureGroup {
    #[default]
    CONNECTORS,
    VOICE,
    LOCAL,
}
impl Enum for FeatureGroup {
    fn label(&self) -> &str {
        match self {
            FeatureGroup::CONNECTORS => "CONNECTORS",
            FeatureGroup::VOICE => "VOICE",
            FeatureGroup::LOCAL => "LOCAL",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "CONNECTORS" => Some(FeatureGroup::CONNECTORS),
            "VOICE" => Some(FeatureGroup::VOICE),
            "LOCAL" => Some(FeatureGroup::LOCAL),
            _ => None,
        }
    }
}
impl std::fmt::Display for FeatureGroup {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for FeatureGroup {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown FeatureGroup: {}", s))
    }
}
impl serde::Serialize for FeatureGroup {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for FeatureGroup {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
