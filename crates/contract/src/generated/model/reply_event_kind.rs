use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum ReplyEventKind {
    #[default]
    SNAPSHOT,
    DELTA,
    DONE,
    FAILED,
    APPROVALNEEDED,
}
impl Enum for ReplyEventKind {
    fn label(&self) -> &str {
        match self {
            ReplyEventKind::SNAPSHOT => "SNAPSHOT",
            ReplyEventKind::DELTA => "DELTA",
            ReplyEventKind::DONE => "DONE",
            ReplyEventKind::FAILED => "FAILED",
            ReplyEventKind::APPROVALNEEDED => "APPROVAL_NEEDED",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "SNAPSHOT" => Some(ReplyEventKind::SNAPSHOT),
            "DELTA" => Some(ReplyEventKind::DELTA),
            "DONE" => Some(ReplyEventKind::DONE),
            "FAILED" => Some(ReplyEventKind::FAILED),
            "APPROVAL_NEEDED" => Some(ReplyEventKind::APPROVALNEEDED),
            _ => None,
        }
    }
}
impl std::fmt::Display for ReplyEventKind {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for ReplyEventKind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown ReplyEventKind: {}", s))
    }
}
impl serde::Serialize for ReplyEventKind {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for ReplyEventKind {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
