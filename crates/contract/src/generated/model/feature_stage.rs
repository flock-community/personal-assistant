use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum FeatureStage {
    #[default]
    NOTINSTALLED,
    INSTALLING,
    NOTSETUP,
    READY,
}
impl Enum for FeatureStage {
    fn label(&self) -> &str {
        match self {
            FeatureStage::NOTINSTALLED => "NOT_INSTALLED",
            FeatureStage::INSTALLING => "INSTALLING",
            FeatureStage::NOTSETUP => "NOT_SET_UP",
            FeatureStage::READY => "READY",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "NOT_INSTALLED" => Some(FeatureStage::NOTINSTALLED),
            "INSTALLING" => Some(FeatureStage::INSTALLING),
            "NOT_SET_UP" => Some(FeatureStage::NOTSETUP),
            "READY" => Some(FeatureStage::READY),
            _ => None,
        }
    }
}
impl std::fmt::Display for FeatureStage {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for FeatureStage {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown FeatureStage: {}", s))
    }
}
impl serde::Serialize for FeatureStage {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for FeatureStage {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
