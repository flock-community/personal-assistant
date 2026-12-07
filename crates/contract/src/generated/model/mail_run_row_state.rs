use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum MailRunRowState {
    #[default]
    PROPOSED,
    INSTRUCTING,
    NOVERDICT,
    NOPROPOSAL,
}
impl Enum for MailRunRowState {
    fn label(&self) -> &str {
        match self {
            MailRunRowState::PROPOSED => "PROPOSED",
            MailRunRowState::INSTRUCTING => "INSTRUCTING",
            MailRunRowState::NOVERDICT => "NO_VERDICT",
            MailRunRowState::NOPROPOSAL => "NO_PROPOSAL",
        }
    }
    fn from_label(s: &str) -> Option<Self> {
        match s {
            "PROPOSED" => Some(MailRunRowState::PROPOSED),
            "INSTRUCTING" => Some(MailRunRowState::INSTRUCTING),
            "NO_VERDICT" => Some(MailRunRowState::NOVERDICT),
            "NO_PROPOSAL" => Some(MailRunRowState::NOPROPOSAL),
            _ => None,
        }
    }
}
impl std::fmt::Display for MailRunRowState {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}
impl std::str::FromStr for MailRunRowState {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_label(s).ok_or_else(|| format!("Unknown MailRunRowState: {}", s))
    }
}
impl serde::Serialize for MailRunRowState {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.label())
    }
}
impl<'de> serde::Deserialize<'de> for MailRunRowState {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <String as serde::Deserialize>::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}
