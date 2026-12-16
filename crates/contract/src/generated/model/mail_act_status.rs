use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum MailActStatus {
    #[default]
    DONE,
    APPROVALNEEDED,
    DENIED,
    STAYS,
}
impl Enum for MailActStatus {
    fn label(&self) -> &str {
        match self {
            MailActStatus::DONE => "DONE",
            MailActStatus::APPROVALNEEDED => "APPROVAL_NEEDED",
            MailActStatus::DENIED => "DENIED",
            MailActStatus::STAYS => "STAYS",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "DONE" => Some(MailActStatus::DONE),
            "APPROVAL_NEEDED" => Some(MailActStatus::APPROVALNEEDED),
            "DENIED" => Some(MailActStatus::DENIED),
            "STAYS" => Some(MailActStatus::STAYS),
            _ => None,
        }
    }
}
impl std::fmt::Display for MailActStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for MailActStatus {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown MailActStatus: {}", s))
    }
}
impl serde::Serialize for MailActStatus {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for MailActStatus {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
