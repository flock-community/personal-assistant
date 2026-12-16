use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum MailProposalAct {
    #[default]
    ARCHIVE,
    REPLY,
    TASK,
    KEEP,
    WAITINGFOR,
    UNSUBSCRIBE,
    INFORM,
}
impl Enum for MailProposalAct {
    fn label(&self) -> &str {
        match self {
            MailProposalAct::ARCHIVE => "ARCHIVE",
            MailProposalAct::REPLY => "REPLY",
            MailProposalAct::TASK => "TASK",
            MailProposalAct::KEEP => "KEEP",
            MailProposalAct::WAITINGFOR => "WAITING_FOR",
            MailProposalAct::UNSUBSCRIBE => "UNSUBSCRIBE",
            MailProposalAct::INFORM => "INFORM",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "ARCHIVE" => Some(MailProposalAct::ARCHIVE),
            "REPLY" => Some(MailProposalAct::REPLY),
            "TASK" => Some(MailProposalAct::TASK),
            "KEEP" => Some(MailProposalAct::KEEP),
            "WAITING_FOR" => Some(MailProposalAct::WAITINGFOR),
            "UNSUBSCRIBE" => Some(MailProposalAct::UNSUBSCRIBE),
            "INFORM" => Some(MailProposalAct::INFORM),
            _ => None,
        }
    }
}
impl std::fmt::Display for MailProposalAct {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for MailProposalAct {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown MailProposalAct: {}", s))
    }
}
impl serde::Serialize for MailProposalAct {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for MailProposalAct {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
