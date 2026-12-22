use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum FeatureFieldKind {
    #[default]
    SWITCH,
    NUMBER,
    CHOICE,
    MULTI,
    TEXT,
    LONGTEXT,
    PATH,
    SECRET,
    FIXED,
    PROSE,
    LINK,
}
impl Enum for FeatureFieldKind {
    fn label(&self) -> &str {
        match self {
            FeatureFieldKind::SWITCH => "SWITCH",
            FeatureFieldKind::NUMBER => "NUMBER",
            FeatureFieldKind::CHOICE => "CHOICE",
            FeatureFieldKind::MULTI => "MULTI",
            FeatureFieldKind::TEXT => "TEXT",
            FeatureFieldKind::LONGTEXT => "LONG_TEXT",
            FeatureFieldKind::PATH => "PATH",
            FeatureFieldKind::SECRET => "SECRET",
            FeatureFieldKind::FIXED => "FIXED",
            FeatureFieldKind::PROSE => "PROSE",
            FeatureFieldKind::LINK => "LINK",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "SWITCH" => Some(FeatureFieldKind::SWITCH),
            "NUMBER" => Some(FeatureFieldKind::NUMBER),
            "CHOICE" => Some(FeatureFieldKind::CHOICE),
            "MULTI" => Some(FeatureFieldKind::MULTI),
            "TEXT" => Some(FeatureFieldKind::TEXT),
            "LONG_TEXT" => Some(FeatureFieldKind::LONGTEXT),
            "PATH" => Some(FeatureFieldKind::PATH),
            "SECRET" => Some(FeatureFieldKind::SECRET),
            "FIXED" => Some(FeatureFieldKind::FIXED),
            "PROSE" => Some(FeatureFieldKind::PROSE),
            "LINK" => Some(FeatureFieldKind::LINK),
            _ => None,
        }
    }
}
impl std::fmt::Display for FeatureFieldKind {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for FeatureFieldKind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown FeatureFieldKind: {}", s))
    }
}
impl serde::Serialize for FeatureFieldKind {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for FeatureFieldKind {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
