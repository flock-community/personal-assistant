use super::super::wirespec::*;
use regex;
use super::mode_definition::ModeDefinition;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ModeCatalog {
    #[serde(rename = "modes")]
    pub modes: Vec<ModeDefinition>,
    #[serde(rename = "sessionDefault")]
    pub session_default: String,
    #[serde(rename = "voiceNoteDefault")]
    pub voice_note_default: String,
    #[serde(rename = "promptLimit")]
    pub prompt_limit: i64,
}
impl ModeCatalog {
    pub fn validate(&self) -> Vec<String> {
        return self.modes.iter().enumerate().flat_map(|(i, el)| el.validate().iter().map(|e| format!("modes[{}].{}", i, e)).collect::<Vec<_>>()).collect::<Vec<_>>();
    }
}
