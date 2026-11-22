use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum ApprovalStatus {
    #[default]
    PENDING,
    ALLOWED,
    DENIED,
    WITHDRAWN,
}
impl Enum for ApprovalStatus {
    fn label(&self) -> &str {
        match self {
            ApprovalStatus::PENDING => "PENDING",
            ApprovalStatus::ALLOWED => "ALLOWED",
            ApprovalStatus::DENIED => "DENIED",
            ApprovalStatus::WITHDRAWN => "WITHDRAWN",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "PENDING" => Some(ApprovalStatus::PENDING),
            "ALLOWED" => Some(ApprovalStatus::ALLOWED),
            "DENIED" => Some(ApprovalStatus::DENIED),
            "WITHDRAWN" => Some(ApprovalStatus::WITHDRAWN),
            _ => None,
        }
    }
}
impl std::fmt::Display for ApprovalStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for ApprovalStatus {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown ApprovalStatus: {}", s))
    }
}
impl serde::Serialize for ApprovalStatus {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for ApprovalStatus {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
