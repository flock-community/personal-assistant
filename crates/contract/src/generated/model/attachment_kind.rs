use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum AttachmentKind {
    #[default]
    IMAGE,
    VIDEO,
    DOCUMENT,
    FILE,
}
impl Enum for AttachmentKind {
    fn label(&self) -> &str {
        match self {
            AttachmentKind::IMAGE => "IMAGE",
            AttachmentKind::VIDEO => "VIDEO",
            AttachmentKind::DOCUMENT => "DOCUMENT",
            AttachmentKind::FILE => "FILE",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "IMAGE" => Some(AttachmentKind::IMAGE),
            "VIDEO" => Some(AttachmentKind::VIDEO),
            "DOCUMENT" => Some(AttachmentKind::DOCUMENT),
            "FILE" => Some(AttachmentKind::FILE),
            _ => None,
        }
    }
}
impl std::fmt::Display for AttachmentKind {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for AttachmentKind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown AttachmentKind: {}", s))
    }
}
impl serde::Serialize for AttachmentKind {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for AttachmentKind {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
