//! Rounds as a Feature (ADR 0040, ADR 0062): the background pass that writes the assistant a brief while the user is
//! idle. Its switch and settings are Harness Settings; this adds when the last Round ran, its brief and "Run now".

use std::sync::Arc;

use async_trait::async_trait;
use pa_application::feature::{
    Action, ActionPlace, Applies, Feature, FeatureDescription, FeatureDetail, FeatureGroup, Field,
    FieldInput, FieldKind, HarnessFeature, Media, Outcome, Reach, Refusal, Setting, Stage,
};
use pa_application::port::inbound::{HarnessSettings, RoundRun, Rounds};
use pa_application::port::outbound::StoreError;
use pa_domain::round::Skip;

pub const ID: &str = "rounds";

pub struct RoundsFeature {
    settings: HarnessFeature,
    rounds: Arc<dyn Rounds>,
}

impl RoundsFeature {
    pub fn new(harness: Arc<dyn HarnessSettings>, rounds: Arc<dyn Rounds>) -> Self {
        let description = FeatureDescription {
            id: ID.into(),
            name: "Rounds".into(),
            summary: "While you are idle, the assistant reads what changed and writes itself a brief for your next \
                      conversation. A Round never acts."
                .into(),
            group: FeatureGroup::Local,
            overview: include_str!("rounds/overview.md").into(),
            surfaces: vec!["The latest developments, read in your next conversation".into()],
            requires: Vec::new(),
            reach: vec![
                Reach::new(
                    "Local only",
                    "Your changed Vault notes, their open checkboxes and the next day's calendar go to the model on \
                     this laptop, in the background.",
                ),
                Reach::new(
                    "Reads mail",
                    "Only with Read the newest inbox mails on: it asks Gmail for the inbox, and only the sender, \
                     subject and snippet or stored summary reach the model.",
                ),
            ],
            crosses: false,
            applies: Applies::Live,
            icon: Some(Media {
                name: "icon.svg",
                content_type: "image/svg+xml",
                bytes: include_bytes!("rounds/icon.svg"),
                caption: "",
            }),
            screenshots: Vec::new(),
        };
        let settings = HarnessFeature::new(description, harness, "rounds.enabled")
            .setting(Setting::new("rounds.quiet_start", "Quiet from").unit("h"))
            .setting(Setting::new("rounds.quiet_end", "Quiet until").unit("h"))
            .setting(Setting::new("rounds.sources.vault", "Read changed notes"))
            .setting(Setting::new("rounds.sources.note_tasks", "Read open checkboxes in notes"))
            .setting(Setting::new("rounds.sources.calendar", "Read the calendar"))
            .setting(
                Setting::new("rounds.sources.mail", "Read the newest inbox mails")
                    .note("Asks Gmail for the inbox in the background."),
            )
            .setting(Setting::new("rounds.interval_minutes", "Every").unit("minutes"))
            .setting(Setting::new("rounds.idle_minutes", "After you are idle for").unit("minutes"))
            .setting(Setting::new("rounds.lookback_hours", "Read notes changed in the last").unit("hours"))
            .setting(Setting::new("rounds.max_round_seconds", "Stop a Round after").unit("seconds"));
        Self { settings, rounds }
    }
}

/// Why a Round did not run, as the client words it.
fn skipped(skip: Skip) -> &'static str {
    match skip {
        Skip::Turn => "No Round ran: a reply is running.",
        Skip::Memory => "No Round ran: the model server is out of memory.",
        Skip::NoSource => "No Round ran: there is nothing to read, no Vault, calendar or mail.",
        Skip::Running => "No Round ran: a Round is already running.",
        Skip::Quiet => "No Round ran: it is in the quiet hours.",
        Skip::Off | Skip::NotIdle | Skip::NotDue => "No Round ran.",
    }
}

#[async_trait]
impl Feature for RoundsFeature {
    fn description(&self) -> &FeatureDescription {
        self.settings.description()
    }

    async fn detail(&self) -> Result<FeatureDetail, StoreError> {
        let mut detail = self.settings.detail().await?;
        let status = self.rounds.status().await?;
        let state = &mut detail.state;
        if state.stage == Stage::Ready && state.status.is_none() {
            if state.on && status.quiet {
                state.status = Some("Quiet hours now: no Round runs.".into());
            } else if let Some(last) = &status.last {
                state.status = Some("Last Round".into());
                state.status_at = Some(last.ended_at);
            } else {
                state.status = Some("No Round yet.".into());
            }
        }
        if let Some(brief) = &status.brief {
            let note = if status.brief_current {
                "The assistant reads this in your next conversation."
            } else {
                "Written on an earlier day: the assistant no longer reads it."
            };
            detail.fields.push(
                Field::new("brief", "Latest brief", FieldKind::Fixed).value(brief.text.clone()).note(note),
            );
        }
        detail.actions.insert(
            0,
            Action::new("run", "Run a Round now", ActionPlace::Settings)
                .note("Runs one now, also while Rounds are off or in the quiet hours. It still gives way to a reply."),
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
        Ok(match self.rounds.run().await? {
            RoundRun::Ran(_) => Ok(()),
            RoundRun::Skipped(skip) => Err(Refusal::Conflict {
                code: format!("round-{}", skip.name()),
                reason: skipped(skip).into(),
            }),
        })
    }
}
