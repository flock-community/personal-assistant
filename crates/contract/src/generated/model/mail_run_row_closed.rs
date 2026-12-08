use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum MailRunRowClosed {
    #[default]
    ARCHIVED,
    KEPT,
    SKIPPED,
    APPLIED,
    SPAM,
    GONE,
}
impl Enum for MailRunRowClosed {
    fn label(&self) -> &str {
        match self {
            MailRunRowClosed::ARCHIVED => "ARCHIVED",
            MailRunRowClosed::KEPT => "KEPT",
            MailRunRowClosed::SKIPPED => "SKIPPED",
            MailRunRowClosed::APPLIED => "APPLIED",
            MailRunRowClosed::SPAM => "SPAM",
            MailRunRowClosed::GONE => "GONE",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "ARCHIVED" => Some(MailRunRowClosed::ARCHIVED),
            "KEPT" => Some(MailRunRowClosed::KEPT),
            "SKIPPED" => Some(MailRunRowClosed::SKIPPED),
            "APPLIED" => Some(MailRunRowClosed::APPLIED),
            "SPAM" => Some(MailRunRowClosed::SPAM),
            "GONE" => Some(MailRunRowClosed::GONE),
            _ => None,
        }
    }
}
impl std::fmt::Display for MailRunRowClosed {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for MailRunRowClosed {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown MailRunRowClosed: {}", s))
    }
}
impl serde::Serialize for MailRunRowClosed {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for MailRunRowClosed {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
