use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum LinkKind {
    #[default]
    TASK,
    MAIL,
}
impl Enum for LinkKind {
    fn label(&self) -> &str {
        match self {
            LinkKind::TASK => "TASK",
            LinkKind::MAIL => "MAIL",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "TASK" => Some(LinkKind::TASK),
            "MAIL" => Some(LinkKind::MAIL),
            _ => None,
        }
    }
}
impl std::fmt::Display for LinkKind {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for LinkKind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown LinkKind: {}", s))
    }
}
impl serde::Serialize for LinkKind {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for LinkKind {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
