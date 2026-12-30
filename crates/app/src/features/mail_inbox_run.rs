//! The Mail Inbox Run as a Feature (ADR 0074, ADR 0069): a pass over a batch of inbox mail that ends in a report on the
//! Mail tab. It requires Mail assist, which gives each mail its summary, check and Proposal. Its switch and settings
//! are Harness Settings; this adds "Run now" and the switch for the Gmail label "Assistant" (ADR 0075).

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
            requires: vec![super::mail_assist::ID.into(), super::gmail::ID.into()],
            reach: vec![
                Reach::new(
                    "The model is local",
                    "Each mail goes to the model on this laptop, as with Mail assist. A run proposes only: it \
                     changes nothing in your Tasks or your Vault, and nothing in Gmail unless you switch on \
                     the label below.",
                ),
                Reach::new(
                    "Writes to Gmail (optional)",
                    "With \"Label the mails a run took\" on, a run asks Gmail to put the label \"Assistant\" on \
                     each mail it takes, and to create the label once if you have none. Gmail learns which \
                     mails the run took. The call carries the mail id only, and each one is written to your \
                     Disclosures. It is off until you give the standing Approval, and you take it back under \
                     Approvals.",
                ),
                Reach::new(
                    "Reads mail",
                    "A run reads the oldest mails of your inbox that no earlier run took, up to the number you set.",
                ),
                Reach::new(
                    "Reads your notes",
                    "Off until you switch on \"Use my notes in the run summary\" on the Settings \
                     tab. Then the summary of a run reads the Notebook pages and Vault notes about the projects \
                     and people in the batch, and the text goes to the local model. Nothing of them is stored, \
                     and a note is never changed.",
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
            .setting(Setting::new("mail_inbox_run.use_notes", "Use my notes in the run summary").note(
                "The summary reads Notebook pages and Vault notes about the mails in the batch and says what \
                     is relevant. It needs the Notebook; with a Vault it also reads the note named after each page.",
            ))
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
        let label = if self.runs.labelling()? {
            Action::new("label_off", "Stop labelling mails", ActionPlace::Settings).note(
                "A run puts the Gmail label \"Assistant\" on each mail it takes. Labels already put on stay.",
            )
        } else {
            Action::new("label_on", "Label the mails a run took", ActionPlace::Settings)
                .note("Off. A run changes nothing in Gmail.")
                .confirm(
                    "Always let a run put the Gmail label \"Assistant\" on each mail it takes, and create the \
                     label if you have none? Each call is the Gmail tool label_assistant with {\"message_id\": \
                     the mail's id}, written to your Disclosures. You can take this back under Approvals.",
                )
        };
        detail.actions.insert(
            0,
            Action::new("run", "Run now", ActionPlace::Settings)
                .note("Reads a batch of inbox mail now. It gives way to a reply."),
        );
        detail.actions.insert(1, label);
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
        match action {
            "run" => {}
            "label_on" => return self.runs.label_on().map(|()| Ok(())),
            "label_off" => return self.runs.label_off().map(|()| Ok(())),
            _ => return self.settings.act(action, argument).await,
        }
        Ok(self.runs.run_now().await?.map_err(|refusal| {
            let (code, reason) = refusal.code_and_text();
            Refusal::Conflict { code: code.into(), reason: reason.into() }
        }))
    }
}

#[cfg(test)]
mod tests {
    use pa_application::port::inbound::Approvals as _;
    use pa_application::settings::Settings;
    use pa_application::testing::Fakes;
    use pa_domain::context::TokenCounter;

    use super::*;

    fn feature() -> (MailInboxRunFeature, pa_application::service::Services) {
        let tokens: Arc<dyn TokenCounter> = Arc::new(|text: &str| text.len());
        let services = pa_application::service::Services::new(
            Fakes::new().with_gmail().ports(),
            Settings::default(),
            tokens,
        )
        .unwrap();
        (MailInboxRunFeature::new(services.harness.clone(), services.mail_inbox_runs.clone()), services)
    }

    async fn labelling_action(feature: &MailInboxRunFeature) -> Action {
        let detail = feature.detail().await.unwrap();
        detail.actions.into_iter().find(|a| a.id.starts_with("label_")).expect("a label action")
    }

    #[tokio::test]
    async fn the_label_is_off_until_its_action_asks_the_exact_request_and_stores_the_standing_approval() {
        let (feature, services) = feature();

        let off = labelling_action(&feature).await;
        assert_eq!(off.id, "label_on");
        let question = off.confirm.expect("the client asks first");
        assert!(question.contains("label_assistant") && question.contains("message_id"), "{question}");
        assert!(services.approvals.standing_always().await.unwrap().is_empty());

        feature.act("label_on", None).await.unwrap().unwrap();

        assert_eq!(labelling_action(&feature).await.id, "label_off");
        assert_eq!(services.approvals.standing_always().await.unwrap().len(), 1);

        feature.act("label_off", None).await.unwrap().unwrap();

        assert_eq!(labelling_action(&feature).await.id, "label_on");
        assert!(services.approvals.standing_always().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn the_features_page_drives_the_label_action_both_ways_through_the_registry() {
        use pa_application::feature::{FeatureChange, FeatureRegistry, Features as _};
        let (feature, services) = feature();
        let registry = FeatureRegistry::new(vec![
            crate::features::gmail::feature(services.harness.clone(), None, true),
            Arc::new(crate::features::mail_assist::feature(services.harness.clone(), false)),
            Arc::new(feature),
        ]);
        let ids = |change: FeatureChange| match change {
            FeatureChange::Changed(view) => view.detail.actions.into_iter().map(|a| a.id).collect::<Vec<_>>(),
            other => panic!("{other:?}"),
        };

        let on = registry.act(ID, "label_on", None).await.unwrap();

        assert!(ids(on).contains(&"label_off".to_string()));
        assert_eq!(services.approvals.standing_always().await.unwrap().len(), 1);
        let off = registry.act(ID, "label_off", None).await.unwrap();
        assert!(ids(off).contains(&"label_on".to_string()));
        assert!(services.approvals.standing_always().await.unwrap().is_empty());
    }

    #[test]
    fn the_reach_says_that_a_run_can_write_to_gmail() {
        let (feature, _) = feature();

        let reach: Vec<String> =
            feature.description().reach.iter().map(|r| format!("{} {}", r.kind, r.text)).collect();

        assert!(
            reach.iter().any(|r| r.contains("Writes to Gmail") && r.contains("\"Assistant\"")),
            "{reach:?}"
        );
        assert!(reach.iter().all(|r| !r.contains("changes nothing in Gmail, your Tasks")));
    }
}
