use super::super::wirespec::*;
use regex;
use super::feature_group::FeatureGroup;
use super::feature_media::FeatureMedia;
use super::feature_menu_item::FeatureMenuItem;
use super::feature_reach::FeatureReach;
use super::feature_stage::FeatureStage;
use super::instant::Instant;
use super::feature_field::FeatureField;
use super::feature_action::FeatureAction;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FeatureView {
    #[serde(rename = "id")]
    pub id: String,
    #[serde(rename = "name")]
    pub name: String,
    #[serde(rename = "summary")]
    pub summary: String,
    #[serde(rename = "group")]
    pub group: FeatureGroup,
    #[serde(rename = "overview")]
    pub overview: String,
    #[serde(rename = "icon")]
    pub icon: Option<String>,
    #[serde(rename = "screenshots")]
    pub screenshots: Vec<FeatureMedia>,
    #[serde(rename = "surfaces")]
    pub surfaces: Vec<String>,
    #[serde(rename = "menu")]
    pub menu: Vec<FeatureMenuItem>,
    #[serde(rename = "requires")]
    pub requires: Vec<String>,
    #[serde(rename = "waitingFor")]
    pub waiting_for: Vec<String>,
    #[serde(rename = "reach")]
    pub reach: Vec<FeatureReach>,
    #[serde(rename = "crosses")]
    pub crosses: bool,
    #[serde(rename = "appliesAtRestart")]
    pub applies_at_restart: bool,
    #[serde(rename = "stage")]
    pub stage: FeatureStage,
    #[serde(rename = "on")]
    pub on: bool,
    #[serde(rename = "confirmed")]
    pub confirmed: bool,
    #[serde(rename = "waitsForRestart")]
    pub waits_for_restart: bool,
    #[serde(rename = "busy")]
    pub busy: bool,
    #[serde(rename = "status")]
    pub status: Option<String>,
    #[serde(rename = "statusAt")]
    pub status_at: Option<Instant>,
    #[serde(rename = "problem")]
    pub problem: Option<String>,
    #[serde(rename = "fields")]
    pub fields: Vec<FeatureField>,
    #[serde(rename = "actions")]
    pub actions: Vec<FeatureAction>,
}
impl FeatureView {
    pub fn validate(&self) -> Vec<String> {
        return vec![self.screenshots.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("screenshots[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>().as_slice(), self.menu.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("menu[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>().as_slice(), self.reach.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("reach[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>().as_slice(), self.status_at.as_ref().map(|it| if !it.validate() { vec![String::from("statusAt")] } else { Vec::<String>::new() }).unwrap_or(Vec::<String>::new()).as_slice(), self.fields.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("fields[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>().as_slice(), self.actions.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("actions[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>().as_slice()].concat();
    }
}
