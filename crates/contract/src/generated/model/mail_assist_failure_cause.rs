use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum MailAssistFailureCause {
    #[default]
    MAILBOX,
    MODEL,
    NOROOM,
}
impl Enum for MailAssistFailureCause {
    fn label(&self) -> &str {
        match self {
            MailAssistFailureCause::MAILBOX => "MAILBOX",
            MailAssistFailureCause::MODEL => "MODEL",
            MailAssistFailureCause::NOROOM => "NO_ROOM",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "MAILBOX" => Some(MailAssistFailureCause::MAILBOX),
            "MODEL" => Some(MailAssistFailureCause::MODEL),
            "NO_ROOM" => Some(MailAssistFailureCause::NOROOM),
            _ => None,
        }
    }
}
impl std::fmt::Display for MailAssistFailureCause {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for MailAssistFailureCause {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown MailAssistFailureCause: {}", s))
    }
}
impl serde::Serialize for MailAssistFailureCause {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for MailAssistFailureCause {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
