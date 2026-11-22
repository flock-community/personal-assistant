use super::super::wirespec::*;
use regex;
use super::connector_switch::ConnectorSwitch;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ConnectorSettings {
    #[serde(rename = "gmail")]
    pub gmail: Option<ConnectorSwitch>,
    #[serde(rename = "webSearch")]
    pub web_search: Option<ConnectorSwitch>,
}
impl ConnectorSettings {
    pub fn validate(&self) -> Vec<String> {
        return vec![self.gmail.as_ref().map(|it| it.validate().iter().map(|e| format!("gmail.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.web_search.as_ref().map(|it| it.validate().iter().map(|e| format!("webSearch.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice()].concat();
    }
}
