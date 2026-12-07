//! The Mail Inbox Run as a Feature (ADR 0074, ADR 0069): a pass over a batch of inbox mail that ends in a report on the
//! Mail tab. It requires Mail assist, which gives each mail its summary, check and Proposal. Its switch and settings
//! are Harness Settings; this adds "Run now".

use std::sync::Arc;

use async_trait::async_trait;
use pa_application::feature::{
    Action, ActionPlace, Applies, Feature, FeatureDescription, FeatureDetail, FeatureGroup, FieldInput,
    HarnessFeature, Media, Outcome, Reach, Refusal, Setting,
};
use pa_application::port::inbound::{HarnessSettings, MailInboxRuns};
use pa_application::port::outbound::StoreError;

pub const ID: &str = "mail-inbox-run";

pub struct MailInboxRunFeature {
    settings: HarnessFeature,
    runs: Arc<dyn MailInboxRuns>,
}

impl MailInboxRunFeature {
    pub fn new(harness: Arc<dyn HarnessSettings>, runs: Arc<dyn MailInboxRuns>) -> Self {
        let description = FeatureDescription {
            id: ID.into(),
            name: "Mail inbox run".into(),
            summary: "Reads a batch of your inbox mail and proposes, for each mail, to archive or keep it. You apply \
                      each Proposal yourself."
                .into(),
            group: FeatureGroup::Local,
            overview: include_str!("mail_inbox_run/overview.md").into(),
            surfaces: vec!["The Inbox run folder in the Mail tab".into()],
            requires: vec![super::mail_assist::ID.into()],
            reach: vec![
                Reach::new(
                    "Local only",
                    "Each mail goes to the model on this laptop, as with Mail assist. A run proposes only: it \
                     changes nothing in Gmail, your Tasks or your Vault.",
                ),
                Reach::new(
                    "Reads mail",
                    "A run reads the oldest mails of your inbox that no earlier run took, up to the number you set.",
                ),
            ],
            crosses: false,
            applies: Applies::Live,
            icon: Some(Media {
                name: "icon.svg",
                content_type: "image/svg+xml",
                bytes: include_bytes!("mail_inbox_run/icon.svg"),
                caption: "",
            }),
            screenshots: Vec::new(),
        };
        let settings = HarnessFeature::new(description, harness, "mail_inbox_run.enabled")
            .setting(
                Setting::new("mail_inbox_run.max_mails", "Open mails in the report")
                    .unit("mails")
                    .note("A run takes only as many mails as bring the open mails up to this number."),
            )
            .setting(
                Setting::new("mail_inbox_run.hours", "Run at hours")
                    .note("Hours of the day, such as 8, 13. A run starts at each, up to a few minutes late."),
            );
        Self { settings, runs }
    }
}

#[async_trait]
impl Feature for MailInboxRunFeature {
    fn description(&self) -> &FeatureDescription {
        self.settings.description()
    }

    async fn detail(&self) -> Result<FeatureDetail, StoreError> {
        let mut detail = self.settings.detail().await?;
        detail.actions.insert(
            0,
            Action::new("run", "Run now", ActionPlace::Settings)
                .note("Reads a batch of inbox mail now. It gives way to a reply."),
        );
        Ok(detail)
    }

    async fn switch(&self, on: bool) -> Result<Outcome, StoreError> {
        self.settings.switch(on).await
    }

    async fn save(&self, inputs: &[FieldInput]) -> Result<Outcome, StoreError> {
        self.settings.save(inputs).await
    }

    async fn set_secret(&self, key: &str, value: &str) -> Result<Outcome, StoreError> {
        self.settings.set_secret(key, value).await
    }

    async fn remove_secret(&self, key: &str) -> Result<Outcome, StoreError> {
        self.settings.remove_secret(key).await
    }

    async fn act(&self, action: &str, argument: Option<&str>) -> Result<Outcome, StoreError> {
        if action != "run" {
            return self.settings.act(action, argument).await;
        }
        Ok(self.runs.run_now().await?.map_err(|refusal| {
            let (code, reason) = refusal.code_and_text();
            Refusal::Conflict { code: code.into(), reason: reason.into() }
        }))
    }
}
