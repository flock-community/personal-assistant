use super::super::wirespec::*;
use regex;
use super::inference_settings::InferenceSettings;
use super::place_settings::PlaceSettings;
use super::onboarding_settings::OnboardingSettings;
use super::context_settings::ContextSettings;
use super::calendar_settings::CalendarSettings;
use super::vault_switch::VaultSwitch;
use super::mail_assist_settings::MailAssistSettings;
use super::mail_inbox_run_settings::MailInboxRunSettings;
use super::round_settings::RoundSettings;
use super::attachment_settings::AttachmentSettings;
use super::transcription_settings::TranscriptionSettings;
use super::approval_settings::ApprovalSettings;
use super::connector_settings::ConnectorSettings;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct HarnessSettings {
    #[serde(rename = "inference")]
    pub inference: Option<InferenceSettings>,
    #[serde(rename = "place")]
    pub place: Option<PlaceSettings>,
    #[serde(rename = "onboarding")]
    pub onboarding: Option<OnboardingSettings>,
    #[serde(rename = "context")]
    pub context: Option<ContextSettings>,
    #[serde(rename = "calendar")]
    pub calendar: Option<CalendarSettings>,
    #[serde(rename = "vault")]
    pub vault: Option<VaultSwitch>,
    #[serde(rename = "mailAssist")]
    pub mail_assist: Option<MailAssistSettings>,
    #[serde(rename = "mailInboxRun")]
    pub mail_inbox_run: Option<MailInboxRunSettings>,
    #[serde(rename = "rounds")]
    pub rounds: Option<RoundSettings>,
    #[serde(rename = "attachments")]
    pub attachments: Option<AttachmentSettings>,
    #[serde(rename = "transcription")]
    pub transcription: Option<TranscriptionSettings>,
    #[serde(rename = "approvals")]
    pub approvals: Option<ApprovalSettings>,
    #[serde(rename = "connectors")]
    pub connectors: Option<ConnectorSettings>,
}
impl HarnessSettings {
    pub fn validate(&self) -> Vec<String> {
        return vec![self.inference.as_ref().map(|it| it.validate().iter().map(|e| format!("inference.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.place.as_ref().map(|it| it.validate().iter().map(|e| format!("place.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.onboarding.as_ref().map(|it| it.validate().iter().map(|e| format!("onboarding.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.context.as_ref().map(|it| it.validate().iter().map(|e| format!("context.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.calendar.as_ref().map(|it| it.validate().iter().map(|e| format!("calendar.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.vault.as_ref().map(|it| it.validate().iter().map(|e| format!("vault.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.mail_assist.as_ref().map(|it| it.validate().iter().map(|e| format!("mailAssist.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.mail_inbox_run.as_ref().map(|it| it.validate().iter().map(|e| format!("mailInboxRun.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.rounds.as_ref().map(|it| it.validate().iter().map(|e| format!("rounds.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.attachments.as_ref().map(|it| it.validate().iter().map(|e| format!("attachments.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.transcription.as_ref().map(|it| it.validate().iter().map(|e| format!("transcription.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.approvals.as_ref().map(|it| it.validate().iter().map(|e| format!("approvals.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice(), self.connectors.as_ref().map(|it| it.validate().iter().map(|e| format!("connectors.{}", e)).collect::<Vec<_>>()).unwrap_or(Vec::<String>::new()).as_slice()].concat();
    }
}
