//! Features (ADR 0069): the optional parts of the assistant the user installs, sets up and switches on, on the Features
//! page. A Feature describes itself, its state, its settings as typed fields and what can be done with it, so the client
//! shows every Feature without knowing any. The registry is the one place the core keeps them; the composition root
//! lists which ones the build ships.

mod harness_backed;
mod tasks;

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};

pub use harness_backed::{HarnessFeature, Secret, Setting};
pub use tasks::TaskSyncFeature;

pub use crate::harness::Applies;
use crate::port::outbound::StoreError;

/// Where the Features page lists a Feature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureGroup {
    /// It reaches a Connector, an outside service.
    Connectors,
    Voice,
    /// It works on this machine only.
    Local,
}

/// One thing a Feature reaches, for the card and the confirm dialog: what it reads, sends or changes, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    /// A short heading, such as "Reads" or "Changes".
    pub kind: String,
    pub text: String,
}

impl Reach {
    pub fn new(kind: &str, text: impl Into<String>) -> Self {
        Self { kind: kind.into(), text: text.into() }
    }
}

/// A file a Feature carries in its build, served to the client by name: its icon or a screenshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Media {
    pub name: &'static str,
    pub content_type: &'static str,
    pub bytes: &'static [u8],
    /// What a screenshot shows; empty for the icon.
    pub caption: &'static str,
}

/// A row a Feature adds to the client's main menu while it is on and waits for no other Feature (ADR 0084). `view`
/// names a view the client carries; the client leaves out a row whose view or icon it does not know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub view: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
}

/// What a Feature says about itself. It does not change while the backend runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeatureDescription {
    /// Stable; what the routes take.
    pub id: String,
    pub name: String,
    /// One sentence for the list.
    pub summary: String,
    pub group: FeatureGroup,
    /// Markdown for the Overview tab.
    pub overview: String,
    /// Where it shows up in the client while it is on.
    pub surfaces: Vec<String>,
    pub menu: Vec<MenuItem>,
    /// The ids of the Features it needs on.
    pub requires: Vec<String>,
    pub reach: Vec<Reach>,
    /// Something it does leaves the Custody Boundary: switching it on first asks the user to confirm its reach.
    pub crosses: bool,
    /// When its switch takes effect.
    pub applies: Applies,
    pub icon: Option<Media>,
    pub screenshots: Vec<Media>,
}

impl FeatureDescription {
    pub fn media(&self, name: &str) -> Option<Media> {
        self.icon.iter().chain(self.screenshots.iter()).find(|media| media.name == name).copied()
    }
}

/// How far the user got with a Feature: Install, then Set up, then the switch (ADR 0069).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Its runtime pieces are not on this machine.
    NotInstalled,
    /// An install of them runs.
    Installing,
    /// A value or a secret it needs is missing.
    NotSetUp,
    /// It can be switched on.
    Ready,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeatureState {
    pub stage: Stage,
    /// The user's switch. It stays as the user set it while a Feature it requires is off.
    pub on: bool,
    /// The user confirmed what it reaches, as it reaches it now. Always true for a Feature that does not cross the
    /// Custody Boundary.
    pub confirmed: bool,
    /// The switch changed and applies when the backend starts again.
    pub waits_for_restart: bool,
    /// Its state changes on its own, such as during an install: the client reads it again soon.
    pub busy: bool,
    /// What it is doing, in a sentence, such as when it last ran.
    pub status: Option<String>,
    /// The time the status speaks of, for the client to show in the user's time.
    pub status_at: Option<DateTime<Utc>>,
    /// What went wrong, in a sentence for the user.
    pub problem: Option<String>,
}

impl FeatureState {
    pub fn new(stage: Stage, on: bool) -> Self {
        Self {
            stage,
            on,
            confirmed: true,
            waits_for_restart: false,
            busy: false,
            status: None,
            status_at: None,
            problem: None,
        }
    }
}

/// Where a secret that is set came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecretSource {
    /// Entered in the client and kept in the Feature's own storage.
    Stored,
    /// The environment or the Keychain; it wins over a stored one.
    Environment,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Switch,
    /// A whole number from `min` to `max`.
    Number {
        min: i64,
        max: i64,
        unit: Option<String>,
    },
    /// One of `options`.
    Choice,
    /// Any of `options`; `values` may also hold values the options no longer list, which a save keeps.
    Multi,
    Text,
    /// A text of several lines, such as a prompt.
    LongText,
    /// A path on this machine, checked when saved.
    Path,
    /// Write-only: the value never comes back, only whether one is set and from where.
    Secret(Option<SecretSource>),
    /// Shown, not changed here.
    Fixed,
    /// Shown as prose under its label, not changed here.
    Prose,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldOption {
    pub value: String,
    pub label: String,
    /// A short fact next to the label, such as a size.
    pub meta: Option<String>,
    pub note: Option<String>,
}

impl FieldOption {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self { value: value.into(), label: label.into(), meta: None, note: None }
    }

    pub fn meta(mut self, meta: impl Into<String>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// One setting of a Feature, as the client renders it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub kind: FieldKind,
    /// The value of a switch ("true" or "false"), a number, a choice, a text, a path or a fixed value.
    pub value: Option<String>,
    /// The values of a multi-choice.
    pub values: Vec<String>,
    pub options: Vec<FieldOption>,
    pub note: Option<String>,
    /// Why it cannot be changed now; None when it can.
    pub locked: Option<String>,
    /// The heading of the part of the settings it is in, saved on its own; None for the one part without a heading.
    pub section: Option<String>,
    /// Shown only while the field under the key, in the same section, holds one of the values.
    pub shown_when: Option<(String, Vec<String>)>,
}

impl Field {
    pub fn new(key: &str, label: &str, kind: FieldKind) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            kind,
            value: None,
            values: Vec::new(),
            options: Vec::new(),
            note: None,
            locked: None,
            section: None,
            shown_when: None,
        }
    }

    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    pub fn values(mut self, values: Vec<String>) -> Self {
        self.values = values;
        self
    }

    pub fn options(mut self, options: Vec<FieldOption>) -> Self {
        self.options = options;
        self
    }

    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    pub fn locked(mut self, why: Option<String>) -> Self {
        self.locked = why;
        self
    }

    pub fn section(mut self, section: impl Into<String>) -> Self {
        self.section = Some(section.into());
        self
    }

    pub fn shown_when(mut self, key: &str, values: &[&str]) -> Self {
        self.shown_when = Some((key.into(), values.iter().map(|value| value.to_string()).collect()));
        self
    }
}

/// Where the client offers an action: with the settings, or under Remove on the Privacy tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionPlace {
    Settings,
    Remove,
}

/// Something the user can make a Feature do: install, run now, remove a download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub id: String,
    /// What the action is for, such as the name of one model; sent back with it.
    pub argument: Option<String>,
    pub label: String,
    pub note: Option<String>,
    pub place: ActionPlace,
    /// The next step the Feature needs, such as its install: the client offers it in the header too.
    pub primary: bool,
    pub enabled: bool,
    /// The question the client asks before it runs the action; None runs it at once.
    pub confirm: Option<String>,
    /// The heading of the part of the settings it is offered in, as `Field::section`.
    pub section: Option<String>,
}

impl Action {
    pub fn new(id: &str, label: impl Into<String>, place: ActionPlace) -> Self {
        Self {
            id: id.into(),
            argument: None,
            label: label.into(),
            note: None,
            place,
            primary: false,
            enabled: true,
            confirm: None,
            section: None,
        }
    }

    pub fn argument(mut self, argument: impl Into<String>) -> Self {
        self.argument = Some(argument.into());
        self
    }

    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    pub fn primary(mut self) -> Self {
        self.primary = true;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn confirm(mut self, question: impl Into<String>) -> Self {
        self.confirm = Some(question.into());
        self
    }

    pub fn section(mut self, section: impl Into<String>) -> Self {
        self.section = Some(section.into());
        self
    }
}

/// What changes about a Feature while the backend runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeatureDetail {
    pub state: FeatureState,
    pub fields: Vec<Field>,
    pub actions: Vec<Action>,
}

/// A Feature as the Features page shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeatureView {
    pub description: FeatureDescription,
    pub detail: FeatureDetail,
    /// The names of the Features it requires that are off now: while any is, it does nothing, whatever its switch.
    pub waiting_for: Vec<String>,
}

/// One value the user saves: `value` for every kind but a multi-choice, which sends `values`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldInput {
    pub key: String,
    pub value: Option<String>,
    pub values: Option<Vec<String>>,
}

/// What the user must decide before a save can go on, such as what happens to the tasks of a project no longer kept.
/// The client sends the answer again with the same values, as a value under `key`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub key: String,
    pub text: String,
    pub options: Vec<FieldOption>,
}

/// Why a Feature did not do what it was asked. Nothing changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// It is not installed or set up, in words.
    NotReady(String),
    /// It crosses the Custody Boundary and the user has not confirmed its reach.
    ConfirmNeeded,
    /// The names of the Features it requires that are off.
    Requires(Vec<String>),
    Invalid {
        key: String,
        reason: String,
    },
    /// The request clashes with the Feature's state; `code` names how, for the client.
    Conflict {
        code: String,
        reason: String,
    },
    Question(Question),
    UnknownAction,
    UnknownField(String),
}

pub type Outcome = Result<(), Refusal>;

/// One optional part of the assistant. Each Feature implements this over the ports it already has; the registry adds
/// the rules that hold for every Feature: what its switch needs and what it waits for.
#[async_trait]
pub trait Feature: Send + Sync {
    fn description(&self) -> &FeatureDescription;

    async fn detail(&self) -> Result<FeatureDetail, StoreError>;

    /// The registry calls it to switch on only when the Feature is ready, what it requires is on, and its reach is
    /// confirmed. Switching on what is on again records the confirmation again.
    async fn switch(&self, on: bool) -> Result<Outcome, StoreError>;

    /// All or none.
    async fn save(&self, inputs: &[FieldInput]) -> Result<Outcome, StoreError>;

    async fn set_secret(&self, key: &str, value: &str) -> Result<Outcome, StoreError>;

    async fn remove_secret(&self, key: &str) -> Result<Outcome, StoreError>;

    async fn act(&self, action: &str, argument: Option<&str>) -> Result<Outcome, StoreError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FeatureChange {
    Changed(Box<FeatureView>),
    /// No Feature has the id.
    Unknown,
    Refused(Refusal),
}

/// The Features page (ADR 0069). The model has none of these controls.
#[async_trait]
pub trait Features: Send + Sync {
    /// Every Feature the build ships, in the order it lists them.
    async fn list(&self) -> Result<Vec<FeatureView>, StoreError>;

    async fn get(&self, id: &str) -> Result<Option<FeatureView>, StoreError>;

    /// Switching on needs the Feature ready and what it requires on, and, when it crosses the Custody Boundary, the
    /// user's confirmation of its reach: `confirmed` gives it.
    async fn switch(&self, id: &str, on: bool, confirmed: bool) -> Result<FeatureChange, StoreError>;

    async fn save(&self, id: &str, inputs: &[FieldInput]) -> Result<FeatureChange, StoreError>;

    async fn set_secret(&self, id: &str, key: &str, value: &str) -> Result<FeatureChange, StoreError>;

    async fn remove_secret(&self, id: &str, key: &str) -> Result<FeatureChange, StoreError>;

    async fn act(&self, id: &str, action: &str, argument: Option<&str>) -> Result<FeatureChange, StoreError>;

    fn media(&self, id: &str, name: &str) -> Option<Media>;
}

/// The Features of the build, in the order the composition root lists them.
pub struct FeatureRegistry {
    features: Vec<Arc<dyn Feature>>,
}

impl FeatureRegistry {
    /// # Panics
    /// When two Features share an id or a menu view, or a Feature requires one that is not listed: each is a mistake
    /// of the build.
    pub fn new(features: Vec<Arc<dyn Feature>>) -> Self {
        let ids: Vec<&str> = features.iter().map(|feature| feature.description().id.as_str()).collect();
        for (index, id) in ids.iter().enumerate() {
            assert!(!ids[..index].contains(id), "two Features have the id {id}");
        }
        let views: Vec<&str> = features
            .iter()
            .flat_map(|feature| feature.description().menu.iter().map(|item| item.view))
            .collect();
        for (index, view) in views.iter().enumerate() {
            assert!(!views[..index].contains(view), "two menu items open the view {view}");
        }
        for feature in &features {
            for required in &feature.description().requires {
                assert!(
                    ids.contains(&required.as_str()),
                    "{} requires {required}, which is not listed",
                    feature.description().id
                );
            }
        }
        Self { features }
    }

    fn find(&self, id: &str) -> Option<&Arc<dyn Feature>> {
        self.features.iter().find(|feature| feature.description().id == id)
    }

    async fn views(&self) -> Result<Vec<FeatureView>, StoreError> {
        let mut details = Vec::with_capacity(self.features.len());
        for feature in &self.features {
            details.push((feature.description().clone(), feature.detail().await?));
        }
        let on: HashMap<String, (bool, String)> = details
            .iter()
            .map(|(description, detail)| {
                (description.id.clone(), (detail.state.on, description.name.clone()))
            })
            .collect();
        Ok(details
            .into_iter()
            .map(|(description, detail)| {
                let waiting_for = description
                    .requires
                    .iter()
                    .filter_map(|id| on.get(id).filter(|(on, _)| !on).map(|(_, name)| name.clone()))
                    .collect();
                FeatureView { description, detail, waiting_for }
            })
            .collect())
    }

    async fn after(&self, id: &str, outcome: Outcome) -> Result<FeatureChange, StoreError> {
        if let Err(refusal) = outcome {
            return Ok(FeatureChange::Refused(refusal));
        }
        Ok(match self.get(id).await? {
            Some(view) => FeatureChange::Changed(Box::new(view)),
            None => FeatureChange::Unknown,
        })
    }
}

fn not_ready(name: &str, stage: Stage) -> String {
    match stage {
        Stage::NotInstalled => format!("{name} is not installed yet."),
        Stage::Installing => format!("{name} is still being installed."),
        Stage::NotSetUp => format!("{name} is not set up yet."),
        Stage::Ready => format!("{name} is ready."),
    }
}

#[async_trait]
impl Features for FeatureRegistry {
    async fn list(&self) -> Result<Vec<FeatureView>, StoreError> {
        self.views().await
    }

    async fn get(&self, id: &str) -> Result<Option<FeatureView>, StoreError> {
        if self.find(id).is_none() {
            return Ok(None);
        }
        Ok(self.views().await?.into_iter().find(|view| view.description.id == id))
    }

    async fn switch(&self, id: &str, on: bool, confirmed: bool) -> Result<FeatureChange, StoreError> {
        let Some(feature) = self.find(id) else { return Ok(FeatureChange::Unknown) };
        if on {
            let Some(view) = self.get(id).await? else { return Ok(FeatureChange::Unknown) };
            let state = &view.detail.state;
            if state.stage != Stage::Ready {
                return Ok(FeatureChange::Refused(Refusal::NotReady(not_ready(
                    &view.description.name,
                    state.stage,
                ))));
            }
            if !view.waiting_for.is_empty() {
                return Ok(FeatureChange::Refused(Refusal::Requires(view.waiting_for)));
            }
            if view.description.crosses && !state.confirmed && !confirmed {
                return Ok(FeatureChange::Refused(Refusal::ConfirmNeeded));
            }
        }
        let outcome = feature.switch(on).await?;
        self.after(id, outcome).await
    }

    async fn save(&self, id: &str, inputs: &[FieldInput]) -> Result<FeatureChange, StoreError> {
        let Some(feature) = self.find(id) else { return Ok(FeatureChange::Unknown) };
        let outcome = feature.save(inputs).await?;
        self.after(id, outcome).await
    }

    async fn set_secret(&self, id: &str, key: &str, value: &str) -> Result<FeatureChange, StoreError> {
        let Some(feature) = self.find(id) else { return Ok(FeatureChange::Unknown) };
        let outcome = feature.set_secret(key, value).await?;
        self.after(id, outcome).await
    }

    async fn remove_secret(&self, id: &str, key: &str) -> Result<FeatureChange, StoreError> {
        let Some(feature) = self.find(id) else { return Ok(FeatureChange::Unknown) };
        let outcome = feature.remove_secret(key).await?;
        self.after(id, outcome).await
    }

    async fn act(&self, id: &str, action: &str, argument: Option<&str>) -> Result<FeatureChange, StoreError> {
        let Some(feature) = self.find(id) else { return Ok(FeatureChange::Unknown) };
        let outcome = feature.act(action, argument).await?;
        self.after(id, outcome).await
    }

    fn media(&self, id: &str, name: &str) -> Option<Media> {
        self.find(id)?.description().media(name)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// A Feature whose state the test sets, recording the switches it was asked for.
    struct Stub {
        description: FeatureDescription,
        state: Mutex<FeatureState>,
        switched: Mutex<Vec<bool>>,
    }

    impl Stub {
        fn new(id: &str, crosses: bool, requires: &[&str], state: FeatureState) -> Arc<Self> {
            Arc::new(Self {
                description: FeatureDescription {
                    id: id.into(),
                    name: id.to_uppercase(),
                    summary: String::new(),
                    group: FeatureGroup::Local,
                    overview: String::new(),
                    surfaces: Vec::new(),
                    menu: Vec::new(),
                    requires: requires.iter().map(ToString::to_string).collect(),
                    reach: Vec::new(),
                    crosses,
                    applies: Applies::Live,
                    icon: None,
                    screenshots: Vec::new(),
                },
                state: Mutex::new(state),
                switched: Mutex::new(Vec::new()),
            })
        }

        fn switched(&self) -> Vec<bool> {
            self.switched.lock().unwrap().clone()
        }
    }

    #[async_trait]
    impl Feature for Stub {
        fn description(&self) -> &FeatureDescription {
            &self.description
        }

        async fn detail(&self) -> Result<FeatureDetail, StoreError> {
            Ok(FeatureDetail {
                state: self.state.lock().unwrap().clone(),
                fields: Vec::new(),
                actions: Vec::new(),
            })
        }

        async fn switch(&self, on: bool) -> Result<Outcome, StoreError> {
            self.switched.lock().unwrap().push(on);
            let mut state = self.state.lock().unwrap();
            state.on = on;
            state.confirmed = true;
            Ok(Ok(()))
        }

        async fn save(&self, _: &[FieldInput]) -> Result<Outcome, StoreError> {
            Ok(Ok(()))
        }

        async fn set_secret(&self, _: &str, _: &str) -> Result<Outcome, StoreError> {
            Ok(Ok(()))
        }

        async fn remove_secret(&self, _: &str) -> Result<Outcome, StoreError> {
            Ok(Ok(()))
        }

        async fn act(&self, _: &str, _: Option<&str>) -> Result<Outcome, StoreError> {
            Ok(Err(Refusal::UnknownAction))
        }
    }

    fn unconfirmed(stage: Stage, on: bool) -> FeatureState {
        FeatureState { confirmed: false, ..FeatureState::new(stage, on) }
    }

    fn registry(features: &[&Arc<Stub>]) -> FeatureRegistry {
        FeatureRegistry::new(features.iter().map(|stub| (*stub).clone() as Arc<dyn Feature>).collect())
    }

    #[tokio::test]
    async fn a_feature_that_crosses_the_custody_boundary_switches_on_only_once_the_user_confirmed_its_reach()
    {
        let mail = Stub::new("mail", true, &[], unconfirmed(Stage::Ready, false));
        let features = registry(&[&mail]);

        assert_eq!(
            features.switch("mail", true, false).await.unwrap(),
            FeatureChange::Refused(Refusal::ConfirmNeeded)
        );
        assert!(mail.switched().is_empty());

        let FeatureChange::Changed(view) = features.switch("mail", true, true).await.unwrap() else {
            panic!()
        };
        assert!(view.detail.state.on);
        assert_eq!(mail.switched(), [true]);
    }

    #[tokio::test]
    async fn a_feature_that_is_not_installed_or_set_up_does_not_switch_on_and_switching_off_always_goes() {
        let voice = Stub::new("voice", false, &[], FeatureState::new(Stage::NotInstalled, true));
        let features = registry(&[&voice]);

        assert_eq!(
            features.switch("voice", true, true).await.unwrap(),
            FeatureChange::Refused(Refusal::NotReady("VOICE is not installed yet.".into()))
        );
        assert!(matches!(features.switch("voice", false, false).await.unwrap(), FeatureChange::Changed(_)));
        assert_eq!(voice.switched(), [false]);
    }

    #[tokio::test]
    async fn a_feature_waits_for_the_one_it_requires_and_keeps_its_switch_while_that_one_is_off() {
        let mail = Stub::new("mail", false, &[], FeatureState::new(Stage::Ready, false));
        let assist = Stub::new("assist", false, &["mail"], FeatureState::new(Stage::Ready, true));
        let features = registry(&[&mail, &assist]);

        let view = features.get("assist").await.unwrap().unwrap();
        assert_eq!(view.waiting_for, ["MAIL"]);
        assert!(view.detail.state.on, "the switch stays as the user set it");

        assert_eq!(
            features.switch("assist", true, true).await.unwrap(),
            FeatureChange::Refused(Refusal::Requires(vec!["MAIL".into()]))
        );

        features.switch("mail", true, false).await.unwrap();
        assert!(features.get("assist").await.unwrap().unwrap().waiting_for.is_empty());
    }

    #[tokio::test]
    async fn an_unknown_feature_is_unknown_to_every_call() {
        let features = registry(&[]);
        assert_eq!(features.get("nope").await.unwrap(), None);
        assert_eq!(features.switch("nope", true, true).await.unwrap(), FeatureChange::Unknown);
        assert_eq!(features.save("nope", &[]).await.unwrap(), FeatureChange::Unknown);
        assert_eq!(features.act("nope", "install", None).await.unwrap(), FeatureChange::Unknown);
        assert_eq!(features.media("nope", "icon.svg"), None);
    }

    #[test]
    #[should_panic(expected = "requires mail, which is not listed")]
    fn a_feature_that_requires_one_the_build_does_not_list_is_a_mistake_of_the_build() {
        let assist = Stub::new("assist", false, &["mail"], FeatureState::new(Stage::Ready, true));
        registry(&[&assist]);
    }

    #[test]
    #[should_panic(expected = "two menu items open the view scheduled")]
    fn two_features_that_add_a_menu_row_for_the_same_view_are_a_mistake_of_the_build() {
        let with_menu = |id: &str| {
            let mut description =
                Stub::new(id, false, &[], FeatureState::new(Stage::Ready, true)).description.clone();
            description.menu = vec![MenuItem { view: "scheduled", label: "Scheduled tasks", icon: "alarm" }];
            Arc::new(Stub {
                description,
                state: Mutex::new(FeatureState::new(Stage::Ready, true)),
                switched: Mutex::new(Vec::new()),
            })
        };
        registry(&[&with_menu("rounds"), &with_menu("reminders")]);
    }
}
