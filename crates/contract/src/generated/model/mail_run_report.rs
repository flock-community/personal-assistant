use super::super::wirespec::*;
use regex;
use super::instant::Instant;
use super::mail_run_outcome::MailRunOutcome;
use super::mail_run_row::MailRunRow;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct MailRunReport {
    #[serde(rename = "id")]
    pub id: i64,
    #[serde(rename = "startedAt")]
    pub started_at: Instant,
    #[serde(rename = "endedAt")]
    pub ended_at: Option<Instant>,
    #[serde(rename = "outcome")]
    pub outcome: Option<MailRunOutcome>,
    #[serde(rename = "summary")]
    pub summary: Option<String>,
    #[serde(rename = "olderNotRead")]
    pub older_not_read: bool,
    #[serde(rename = "open")]
    pub open: i64,
    #[serde(rename = "running")]
    pub running: bool,
    #[serde(rename = "rows")]
    pub rows: Vec<MailRunRow>,
}
impl MailRunReport {
    pub fn validate(&self) -> Vec<String> {
        return vec![if !self.started_at.validate() { vec![String::from("startedAt")] } else { Vec::<String>::new() }.as_slice(), self.ended_at.as_ref().map(|it| if !it.validate() { vec![String::from("endedAt")] } else { Vec::<String>::new() }).unwrap_or(Vec::<String>::new()).as_slice(), self.rows.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("rows[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>().as_slice()].concat();
    }
}
