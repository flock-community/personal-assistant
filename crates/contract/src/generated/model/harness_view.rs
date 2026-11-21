use super::super::wirespec::*;
use regex;
use super::harness_settings::HarnessSettings;
use super::fixed_setting::FixedSetting;
use super::secret_status::SecretStatus;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct HarnessView {
    #[serde(rename = "settings")]
    pub settings: HarnessSettings,
    #[serde(rename = "defaults")]
    pub defaults: HarnessSettings,
    #[serde(rename = "overridden")]
    pub overridden: Vec<String>,
    #[serde(rename = "atRestart")]
    pub at_restart: Vec<String>,
    #[serde(rename = "restartPending")]
    pub restart_pending: Vec<String>,
    #[serde(rename = "fixed")]
    pub fixed: Vec<FixedSetting>,
    #[serde(rename = "secrets")]
    pub secrets: Vec<SecretStatus>,
    #[serde(rename = "unreachable")]
    pub unreachable: Vec<String>,
}
impl HarnessView {
    pub fn validate(&self) -> Vec<String> {
        return vec![self.settings.validate().iter().map(|e| format!("settings.{}", e)).collect::<Vec<_>>().as_slice(), self.defaults.validate().iter().map(|e| format!("defaults.{}", e)).collect::<Vec<_>>().as_slice(), self.fixed.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("fixed[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>().as_slice(), self.secrets.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("secrets[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>().as_slice()].concat();
    }
}
