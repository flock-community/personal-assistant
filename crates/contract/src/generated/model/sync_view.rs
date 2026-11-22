use super::super::wirespec::*;
use regex;
use super::instant::Instant;
use super::sync_project::SyncProject;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SyncView {
    #[serde(rename = "id")]
    pub id: String,
    #[serde(rename = "name")]
    pub name: String,
    #[serde(rename = "tokenSet")]
    pub token_set: bool,
    #[serde(rename = "connected")]
    pub connected: bool,
    #[serde(rename = "changesApproved")]
    pub changes_approved: bool,
    #[serde(rename = "syncedAt")]
    pub synced_at: Option<Instant>,
    #[serde(rename = "problem")]
    pub problem: Option<String>,
    #[serde(rename = "deletesWaiting")]
    pub deletes_waiting: i64,
    #[serde(rename = "intervalMinutes")]
    pub interval_minutes: i64,
    #[serde(rename = "keepAll")]
    pub keep_all: bool,
    #[serde(rename = "keptIds")]
    pub kept_ids: Vec<String>,
    #[serde(rename = "running")]
    pub running: bool,
    #[serde(rename = "projects")]
    pub projects: Vec<SyncProject>,
}
impl SyncView {
    pub fn validate(&self) -> Vec<String> {
        return vec![self.synced_at.as_ref().map(|it| if !it.validate() { vec![String::from("syncedAt")] } else { Vec::<String>::new() }).unwrap_or(Vec::<String>::new()).as_slice(), self.projects.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("projects[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>().as_slice()].concat();
    }
}
