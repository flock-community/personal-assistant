use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum FeatureActionPlace {
    #[default]
    SETTINGS,
    REMOVE,
}
impl Enum for FeatureActionPlace {
    fn label(&self) -> &str {
        match self {
            FeatureActionPlace::SETTINGS => "SETTINGS",
            FeatureActionPlace::REMOVE => "REMOVE",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "SETTINGS" => Some(FeatureActionPlace::SETTINGS),
            "REMOVE" => Some(FeatureActionPlace::REMOVE),
            _ => None,
        }
    }
}
impl std::fmt::Display for FeatureActionPlace {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for FeatureActionPlace {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown FeatureActionPlace: {}", s))
    }
}
impl serde::Serialize for FeatureActionPlace {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for FeatureActionPlace {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
