use super::super::wirespec::*;
use regex;
use super::speech_model_view::SpeechModelView;
use super::speech_install::SpeechInstall;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct TranscriptionView {
    #[serde(rename = "enabled")]
    pub enabled: bool,
    #[serde(rename = "model")]
    pub model: String,
    #[serde(rename = "idleMinutes")]
    pub idle_minutes: i64,
    #[serde(rename = "program")]
    pub program: Option<String>,
    #[serde(rename = "installer")]
    pub installer: Option<String>,
    #[serde(rename = "models")]
    pub models: Vec<SpeechModelView>,
    #[serde(rename = "server")]
    pub server: String,
    #[serde(rename = "serverModel")]
    pub server_model: Option<String>,
    #[serde(rename = "install")]
    pub install: SpeechInstall,
}
impl TranscriptionView {
    pub fn validate(&self) -> Vec<String> {
        return vec![self.models.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("models[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>().as_slice(), self.install.validate().iter().map(|e| format!("install.{}", e)).collect::<Vec<_>>().as_slice()].concat();
    }
}
