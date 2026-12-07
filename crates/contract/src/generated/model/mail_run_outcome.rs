use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum MailRunOutcome {
    #[default]
    DONE,
    STOPPED,
    REFUSED,
    MAILBOXERROR,
    FAILED,
}
impl Enum for MailRunOutcome {
    fn label(&self) -> &str {
        match self {
            MailRunOutcome::DONE => "DONE",
            MailRunOutcome::STOPPED => "STOPPED",
            MailRunOutcome::REFUSED => "REFUSED",
            MailRunOutcome::MAILBOXERROR => "MAILBOX_ERROR",
            MailRunOutcome::FAILED => "FAILED",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "DONE" => Some(MailRunOutcome::DONE),
            "STOPPED" => Some(MailRunOutcome::STOPPED),
            "REFUSED" => Some(MailRunOutcome::REFUSED),
            "MAILBOX_ERROR" => Some(MailRunOutcome::MAILBOXERROR),
            "FAILED" => Some(MailRunOutcome::FAILED),
            _ => None,
        }
    }
}
impl std::fmt::Display for MailRunOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for MailRunOutcome {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown MailRunOutcome: {}", s))
    }
}
impl serde::Serialize for MailRunOutcome {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for MailRunOutcome {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
