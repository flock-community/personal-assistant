use super::super::wirespec::*;
use regex;
use super::session_id::SessionId;
use super::instant::Instant;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SessionSummary {
    #[serde(rename = "sessionId")]
    pub session_id: SessionId,
    #[serde(rename = "openedAt")]
    pub opened_at: Instant,
    #[serde(rename = "closedAt")]
    pub closed_at: Option<Instant>,
    #[serde(rename = "thread")]
    pub thread: Option<String>,
    #[serde(rename = "title")]
    pub title: Option<String>,
    #[serde(rename = "lastActivityAt")]
    pub last_activity_at: Instant,
}
impl SessionSummary {
    pub fn validate(&self) -> Vec<String> {
        return vec![if !self.session_id.validate() { vec![String::from("sessionId")] } else { Vec::<String>::new() }.as_slice(), if !self.opened_at.validate() { vec![String::from("openedAt")] } else { Vec::<String>::new() }.as_slice(), self.closed_at.as_ref().map(|it| if !it.validate() { vec![String::from("closedAt")] } else { Vec::<String>::new() }).unwrap_or(Vec::<String>::new()).as_slice(), if !self.last_activity_at.validate() { vec![String::from("lastActivityAt")] } else { Vec::<String>::new() }.as_slice()].concat();
    }
}
