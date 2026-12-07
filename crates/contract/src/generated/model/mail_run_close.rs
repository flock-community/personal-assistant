use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum MailRunClose {
    #[default]
    KEPT,
    SKIPPED,
}
impl Enum for MailRunClose {
    fn label(&self) -> &str {
        match self {
            MailRunClose::KEPT => "KEPT",
            MailRunClose::SKIPPED => "SKIPPED",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "KEPT" => Some(MailRunClose::KEPT),
            "SKIPPED" => Some(MailRunClose::SKIPPED),
            _ => None,
        }
    }
}
impl std::fmt::Display for MailRunClose {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for MailRunClose {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown MailRunClose: {}", s))
    }
}
impl serde::Serialize for MailRunClose {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for MailRunClose {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
