//! A task Extension as a Feature (ADR 0069): the token, the switch that connects it, the kept projects and the
//! interval of its Sync, over the same `TaskSync` port as `/sync` (ADR 0046, ADR 0047, ADR 0051). It names no Connector:
//! every text is written from the name the Extension gives.

use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::tasks::{Kept, Unkept};

use super::{
    Action, ActionPlace, Applies, Feature, FeatureDescription, FeatureDetail, FeatureGroup, FeatureState,
    Field, FieldInput, FieldKind, FieldOption, Media, Outcome, Question, Reach, Refusal, SecretSource, Stage,
};
use crate::port::inbound::{SyncChange, SyncView, TaskSync};
use crate::port::outbound::{ExtensionDescription, StoreError, TOKEN_KEY};

/// The value of the kept projects that keeps every project, also one created later.
pub const ALL_PROJECTS: &str = "*";

const PROJECTS: &str = "projects";
const INTERVAL: &str = "interval";
const UNKEPT: &str = "unkept";

pub struct TaskSyncFeature {
    sync: Arc<dyn TaskSync>,
    description: FeatureDescription,
    no_credential: bool,
}

impl TaskSyncFeature {
    pub fn new(
        sync: Arc<dyn TaskSync>,
        extension: &ExtensionDescription,
        icon: Option<Media>,
        screenshots: Vec<Media>,
    ) -> Self {
        let name = &extension.name;
        let no_credential = extension.no_credential;
        let tasks = if extension.shared { "open tasks assigned to you or to nobody in" } else { "tasks of" };
        let reads = if extension.shared {
            format!(
                "The open tasks assigned to you or to nobody at {name}, in every project, on every Sync. It keeps here only \
                 those of the projects you choose. A task that goes to someone else is removed here."
            )
        } else {
            format!(
                "Your {name} projects and all their tasks and sub-tasks, on every Sync. It keeps here only those of \
                 the projects you choose."
            )
        };
        let adds_and_deletes = if extension.shared {
            format!(
                "A task or sub-task you add to a kept project here is added at {name}, assigned to you, where your team \
                 sees it. A task you delete here is not deleted at {name}: it comes back here after a few Syncs."
            )
        } else {
            format!(
                "A task or sub-task you add to a kept project here is added at {name}, and one you delete here is \
                 deleted at {name}, with its sub-tasks."
            )
        };
        let overview = if no_credential {
            format!(
                "The {tasks} the {name} projects you choose show up in Tasks as Linked Tasks, next to your own. A Sync \
                 reads what changed at {name} every few minutes, and what you change here is sent back to {name}.\n\n\
                 No token is needed: {name} is a local app.\n\n\
                 The assistant does not use {name} in a conversation: the model has no tool for it."
            )
        } else {
            format!(
                "The {tasks} the {name} projects you choose show up in Tasks as Linked Tasks, next to your own. A Sync \
                 reads what changed at {name} every few minutes, and what you change here is sent back to {name}.\n\n\
                 It needs a token from {name}. The token is kept in the assistant's database and never shown again.\n\n\
                 The assistant does not use {name} in a conversation: the model has no tool for it."
            )
        };
        let description = FeatureDescription {
            id: extension.id.clone(),
            name: name.clone(),
            summary: format!(
                "Keeps the {tasks} the {name} projects you choose here as Linked Tasks, and carries your changes back to {name}."
            ),
            group: FeatureGroup::Connectors,
            overview,
            surfaces: vec![
                format!("Linked projects and tasks from {name} in Tasks"),
                "The Sync of each linked project".into(),
            ],
            requires: Vec::new(),
            reach: vec![
                Reach::new("Reads", reads),
                Reach::new(
                    "Changes",
                    format!(
                        "A task you complete or reopen here is completed or reopened at {name}. The title, description and \
                         due day you change here are changed at {name}; a due day you set keeps the time of day the task \
                         has there, and the due day of a task that repeats is changed in {name} only. When a field also \
                         changed at {name}, {name}'s value is kept and you are told."
                    ),
                ),
                Reach::new("Adds and deletes", adds_and_deletes),
                Reach::new("Sends", "Nothing from your conversations."),
            ],
            crosses: !no_credential,
            applies: Applies::Live,
            icon,
            screenshots,
        };
        Self { sync, description, no_credential }
    }

    fn id(&self) -> &str {
        &self.description.id
    }

    /// The Connector's own name, as the Extension gave it.
    fn connector(&self) -> &str {
        &self.description.name
    }

    async fn view(&self) -> Result<Option<SyncView>, StoreError> {
        Ok(self.sync.list().await?.into_iter().find(|view| view.extension.id == self.id()))
    }

    fn changed(&self, change: SyncChange) -> Outcome {
        let name = self.connector();
        match change {
            SyncChange::Saved(_) => Ok(()),
            SyncChange::UnknownExtension => {
                Err(Refusal::NotReady(format!("{name} is not part of this build.")))
            }
            SyncChange::NoToken => Err(Refusal::NotReady(format!("{name} needs a token first."))),
            SyncChange::NotConnected => Err(Refusal::Conflict {
                code: "not-connected".into(),
                reason: format!("Turn {name} on first."),
            }),
            SyncChange::Connected => Err(Refusal::Conflict {
                code: "connected".into(),
                reason: format!(
                    "Turn {name} off before you replace or remove the token: another token can be another account."
                ),
            }),
            SyncChange::Invalid => Err(Refusal::Invalid { key: INTERVAL.into(), reason: interval_rule() }),
            SyncChange::InvalidAccount { key, reason } => Err(Refusal::Invalid { key: key.into(), reason }),
            SyncChange::AccountInUse => Err(Refusal::Conflict {
                code: "account-in-use".into(),
                reason: format!(
                    "The {name} tasks kept here belong to the account you had. Choose Remove its data on the Privacy \
                     tab first."
                ),
            }),
            // Answered by `save`, which knows the names to ask about.
            SyncChange::ChoiceNeeded => {
                Err(Refusal::Conflict { code: "choice-needed".into(), reason: String::new() })
            }
        }
    }

    fn question(&self, view: &SyncView, kept: &Kept) -> Question {
        let dropped: Vec<&str> = view
            .projects
            .iter()
            .filter(|project| view.settings.kept.holds(&project.id) && !kept.holds(&project.id))
            .map(|project| project.name.as_str())
            .collect();
        let which = if dropped.is_empty() { "some projects".to_string() } else { dropped.join(", ") };
        let name = self.connector();
        Question {
            key: UNKEPT.into(),
            text: format!(
                "You stop keeping {which}. {name} keeps everything. What happens to their tasks here?"
            ),
            options: vec![
                FieldOption::new("keep", "Keep the tasks here, not linked"),
                FieldOption::new("remove", "Remove the tasks and the project here"),
            ],
        }
    }
}

fn interval_rule() -> String {
    "A whole number of minutes from 1 to 1440.".into()
}

fn state(view: &SyncView, name: &str) -> FeatureState {
    let connected = view.settings.connected_at.is_some();
    let stage = if view.token_set || connected { Stage::Ready } else { Stage::NotSetUp };
    let mut state = FeatureState::new(stage, connected);
    state.confirmed = connected && view.settings.approves_changes().is_some();
    state.busy = view.status.running;
    if connected {
        if view.status.running {
            state.status = Some("A Sync is under way.".into());
        } else if let Some(at) = view.status.synced_at {
            state.status = Some("Last Sync".into());
            state.status_at = Some(at);
        } else {
            state.status = Some("No Sync yet.".into());
        }
        state.problem = if !state.confirmed {
            Some(format!(
                "What {name} changes has grown since you turned it on. Until you confirm it again, changes you make to \
                 {name} tasks here wait and are not sent."
            ))
        } else if !view.token_set {
            Some("No token is stored now, so nothing is read.".into())
        } else {
            view.status.problem.clone()
        };
    } else {
        state.status = Some("Off. Nothing is read or sent.".into());
    }
    state
}

fn fields(view: &SyncView, name: &str, no_credential: bool) -> Vec<Field> {
    let connected = view.settings.connected_at.is_some();
    let mut fields = if no_credential {
        Vec::new()
    } else {
        let token_field = Field::new(
            TOKEN_KEY,
            "API token",
            FieldKind::Secret(view.token_set.then_some(SecretSource::Stored)),
        )
        .note("Kept in the assistant's database and not shown again.")
        .locked(connected.then(|| {
            format!("Turn {name} off before you replace or remove the token: another token can be another account.")
        }));
        let why = connected.then(|| {
            format!("Turn {name} off before you change this: the tasks kept here belong to this account.")
        });
        let mut account: Vec<Field> = view
            .account
            .iter()
            .map(|entry| {
                Field::new(entry.key, entry.label, FieldKind::Text)
                    .value(entry.value.clone().unwrap_or_default())
                    .note(entry.note)
                    .locked(why.clone())
            })
            .collect();
        if account.is_empty() {
            vec![token_field]
        } else {
            let note = if view.token_set {
                "A token is stored and not shown again. Enter one to replace it."
            } else {
                "Kept in the assistant's database and not shown again."
            };
            account.push(Field::new(TOKEN_KEY, "API token", FieldKind::Password).note(note).locked(why));
            account
        }
    };
    if !no_credential && !(view.token_set || connected) {
        return fields;
    }
    let locked = (!connected).then(|| format!("Turn {name} on to choose what it keeps."));
    let mut options = vec![FieldOption::new(ALL_PROJECTS, "All projects, also new ones")];
    options.extend(view.projects.iter().map(|project| {
        let option = FieldOption::new(&project.id, &project.name);
        if project.archived { option.meta("archived") } else { option }
    }));
    let values = match &view.settings.kept {
        Kept::All => vec![ALL_PROJECTS.to_string()],
        Kept::Some(ids) => ids.clone(),
    };
    let mut projects = Field::new(PROJECTS, "Projects to keep", FieldKind::Multi)
        .options(options)
        .values(values)
        .locked(locked.clone());
    projects.note = match (view.projects.is_empty(), view.status.deletes_waiting) {
        (true, _) => Some("No projects read yet.".into()),
        (false, 0) => None,
        (false, waiting) => Some(format!("{waiting} deleted tasks are removed at the next Sync.")),
    };
    fields.push(projects);
    fields.push(
        Field::new(
            INTERVAL,
            "Minutes between two Syncs",
            FieldKind::Number { min: 1, max: 1440, unit: Some("minutes".into()) },
        )
        .value(view.settings.interval_minutes.to_string())
        .locked(locked),
    );
    fields
}

fn actions(view: &SyncView, name: &str) -> Vec<Action> {
    let connected = view.settings.connected_at.is_some();
    let forgets = if view.account.is_empty() {
        "The kept projects, the interval and the Linked Tasks stay."
    } else {
        "The kept projects, the interval and the Linked Tasks stay, and the account too while there are Linked Tasks."
    };
    vec![
        Action::new("sync", "Sync now", ActionPlace::Settings).enabled(connected && !view.status.running),
        Action::new("forget", "Forget setup", ActionPlace::Remove)
            .note(format!("Turns {name} off and removes its token. {forgets}"))
            .confirm(format!(
                "Forget the setup of {name}? It is turned off and its token is removed. {forgets}"
            ))
            .enabled(connected || view.token_set),
        Action::new("remove-data", "Remove its data", ActionPlace::Remove)
            .note(if connected {
                format!("Turn {name} off first: its next Sync would bring the copy back.")
            } else {
                format!(
                    "Erases the copy kept here: the linked projects, their tasks and sub-tasks. Nothing is deleted at \
                     {name}, which keeps everything."
                )
            })
            .confirm(format!(
                "Remove what {name} brought in? The linked projects, their tasks and sub-tasks are erased here. Nothing \
                 is deleted at {name}, which keeps everything. Your own tasks stay, and the token and the kept projects \
                 stay too."
            ))
            .enabled(!connected),
    ]
}

#[async_trait]
impl Feature for TaskSyncFeature {
    fn description(&self) -> &FeatureDescription {
        &self.description
    }

    async fn detail(&self) -> Result<FeatureDetail, StoreError> {
        let name = self.connector();
        let no_credential = self.no_credential;
        Ok(match self.view().await? {
            Some(view) => FeatureDetail {
                state: state(&view, name),
                fields: fields(&view, name, no_credential),
                actions: actions(&view, name),
            },
            None => FeatureDetail {
                state: FeatureState::new(Stage::NotSetUp, false),
                fields: Vec::new(),
                actions: Vec::new(),
            },
        })
    }

    async fn switch(&self, on: bool) -> Result<Outcome, StoreError> {
        if on {
            return Ok(self.changed(self.sync.connect(self.id()).await?));
        }
        Ok(match self.sync.disconnect(self.id()).await? {
            Some(_) => Ok(()),
            None => self.changed(SyncChange::UnknownExtension),
        })
    }

    async fn save(&self, inputs: &[FieldInput]) -> Result<Outcome, StoreError> {
        let Some(view) = self.view().await? else { return Ok(self.changed(SyncChange::UnknownExtension)) };
        let (account, inputs): (Vec<&FieldInput>, Vec<&FieldInput>) = inputs.iter().partition(|input| {
            !view.account.is_empty()
                && (input.key == TOKEN_KEY || view.account.iter().any(|entry| entry.key == input.key))
        });
        if !account.is_empty() {
            // The account is saved while off and the rest while on, so no save can hold both.
            if !inputs.is_empty() {
                let connected = view.settings.connected_at.is_some();
                return Ok(self.changed(if connected {
                    SyncChange::Connected
                } else {
                    SyncChange::NotConnected
                }));
            }
            let (token, values): (Vec<_>, Vec<_>) = account
                .into_iter()
                .map(|input| (input.key.clone(), input.value.clone().unwrap_or_default()))
                .partition(|(key, _)| key == TOKEN_KEY);
            let token = token.first().map(|(_, token)| token.as_str());
            return Ok(self.changed(self.sync.set_account(self.id(), &values, token).await?));
        }
        let mut kept = view.settings.kept.clone();
        let mut interval = view.settings.interval_minutes;
        let mut unkept = None;
        for input in inputs {
            match input.key.as_str() {
                PROJECTS => {
                    let values = input.values.clone().unwrap_or_default();
                    kept = if values.iter().any(|value| value == ALL_PROJECTS) {
                        Kept::All
                    } else {
                        Kept::Some(values)
                    };
                }
                INTERVAL => {
                    match input.value.as_deref().map(str::trim).and_then(|value| value.parse().ok()) {
                        Some(minutes) => interval = minutes,
                        None => {
                            return Ok(Err(Refusal::Invalid {
                                key: INTERVAL.into(),
                                reason: interval_rule(),
                            }));
                        }
                    }
                }
                UNKEPT => match input.value.as_deref() {
                    Some("keep") => unkept = Some(Unkept::Keep),
                    Some("remove") => unkept = Some(Unkept::Remove),
                    _ => {
                        return Ok(Err(Refusal::Invalid {
                            key: UNKEPT.into(),
                            reason: "Either keep or remove.".into(),
                        }));
                    }
                },
                other => return Ok(Err(Refusal::UnknownField(other.into()))),
            }
        }
        Ok(match self.sync.save(self.id(), kept.clone(), interval, unkept).await? {
            SyncChange::ChoiceNeeded => Err(Refusal::Question(self.question(&view, &kept))),
            change => self.changed(change),
        })
    }

    async fn set_secret(&self, key: &str, value: &str) -> Result<Outcome, StoreError> {
        if key != TOKEN_KEY {
            return Ok(Err(Refusal::UnknownField(key.into())));
        }
        Ok(match self.sync.set_token(self.id(), value).await? {
            SyncChange::Invalid => {
                Err(Refusal::Invalid { key: TOKEN_KEY.into(), reason: "The token is blank.".into() })
            }
            change => self.changed(change),
        })
    }

    async fn remove_secret(&self, key: &str) -> Result<Outcome, StoreError> {
        if key != TOKEN_KEY {
            return Ok(Err(Refusal::UnknownField(key.into())));
        }
        Ok(self.changed(self.sync.remove_token(self.id()).await?))
    }

    async fn act(&self, action: &str, _: Option<&str>) -> Result<Outcome, StoreError> {
        match action {
            "sync" => Ok(match self.sync.run_now(self.id()).await? {
                Some(_) => Ok(()),
                None => self.changed(SyncChange::UnknownExtension),
            }),
            "forget" => {
                if self.sync.disconnect(self.id()).await?.is_none() {
                    return Ok(self.changed(SyncChange::UnknownExtension));
                }
                Ok(self.changed(self.sync.remove_token(self.id()).await?))
            }
            "remove-data" => Ok(match self.sync.remove_local(self.id()).await? {
                SyncChange::Connected => Err(Refusal::Conflict {
                    code: "connected".into(),
                    reason: format!(
                        "Turn {} off first: its next Sync would bring the copy back.",
                        self.connector()
                    ),
                }),
                change => self.changed(change),
            }),
            _ => Ok(Err(Refusal::UnknownAction)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use chrono::Utc;
    use pa_domain::model::ApprovalId;
    use pa_domain::tasks::{CONSENT_VERSION, Consent, ExtensionSettings, RemoteProject};

    use super::*;
    use crate::feature::{FeatureChange, FeatureRegistry, Features};
    use crate::port::inbound::{AccountValue, SyncStatus};

    /// The task Syncs of one Extension, kept in memory: what `Syncs` answers, without a Connector.
    struct FakeSync {
        view: Mutex<SyncView>,
        /// A save that drops a kept project asks for `unkept` first.
        asks: bool,
        saved: Mutex<Vec<(Kept, u32, Option<Unkept>)>>,
    }

    impl FakeSync {
        fn new(token_set: bool, connected: bool) -> Arc<Self> {
            let settings = ExtensionSettings {
                connected_at: connected.then(Utc::now),
                consent: connected.then(|| Consent { id: ApprovalId::mint(), version: CONSENT_VERSION }),
                kept: Kept::Some(vec!["p1".into()]),
                interval_minutes: 5,
            };
            Arc::new(Self {
                view: Mutex::new(SyncView {
                    extension: ExtensionDescription {
                        id: "acme".into(),
                        name: "Acme".into(),
                        no_credential: false,
                        shared: false,
                    },
                    token_set,
                    account: Vec::new(),
                    settings,
                    status: SyncStatus::default(),
                    projects: vec![
                        RemoteProject { id: "p1".into(), name: "Work".into(), archived: false },
                        RemoteProject { id: "p2".into(), name: "Home".into(), archived: false },
                    ],
                }),
                asks: true,
                saved: Mutex::new(Vec::new()),
            })
        }

        fn saved(&self) -> SyncChange {
            SyncChange::Saved(Box::new(self.view.lock().unwrap().clone()))
        }
    }

    #[async_trait]
    impl TaskSync for FakeSync {
        async fn list(&self) -> Result<Vec<SyncView>, StoreError> {
            Ok(vec![self.view.lock().unwrap().clone()])
        }

        async fn connect(&self, _: &str) -> Result<SyncChange, StoreError> {
            let mut view = self.view.lock().unwrap();
            if !view.token_set {
                return Ok(SyncChange::NoToken);
            }
            view.settings.connected_at = Some(Utc::now());
            view.settings.consent = Some(Consent { id: ApprovalId::mint(), version: CONSENT_VERSION });
            drop(view);
            Ok(self.saved())
        }

        async fn disconnect(&self, _: &str) -> Result<Option<SyncView>, StoreError> {
            self.view.lock().unwrap().settings.connected_at = None;
            Ok(Some(self.view.lock().unwrap().clone()))
        }

        async fn save(
            &self,
            _: &str,
            kept: Kept,
            interval_minutes: u32,
            unkept: Option<Unkept>,
        ) -> Result<SyncChange, StoreError> {
            let dropped = !kept.holds("p1");
            if self.asks && dropped && unkept.is_none() {
                return Ok(SyncChange::ChoiceNeeded);
            }
            if !(1..=1440).contains(&interval_minutes) {
                return Ok(SyncChange::Invalid);
            }
            self.saved.lock().unwrap().push((kept.clone(), interval_minutes, unkept));
            let mut view = self.view.lock().unwrap();
            view.settings.kept = kept;
            view.settings.interval_minutes = interval_minutes;
            drop(view);
            Ok(self.saved())
        }

        async fn set_account(
            &self,
            _: &str,
            values: &[(String, String)],
            token: Option<&str>,
        ) -> Result<SyncChange, StoreError> {
            let mut view = self.view.lock().unwrap();
            for entry in &mut view.account {
                if let Some((_, value)) = values.iter().find(|(key, _)| key == entry.key) {
                    entry.value = Some(value.clone());
                }
            }
            view.token_set |= token.is_some();
            drop(view);
            Ok(self.saved())
        }

        async fn set_token(&self, _: &str, token: &str) -> Result<SyncChange, StoreError> {
            let mut view = self.view.lock().unwrap();
            if view.settings.connected_at.is_some() {
                return Ok(SyncChange::Connected);
            }
            if token.trim().is_empty() {
                return Ok(SyncChange::Invalid);
            }
            view.token_set = true;
            drop(view);
            Ok(self.saved())
        }

        async fn remove_token(&self, _: &str) -> Result<SyncChange, StoreError> {
            let mut view = self.view.lock().unwrap();
            if view.settings.connected_at.is_some() {
                return Ok(SyncChange::Connected);
            }
            view.token_set = false;
            drop(view);
            Ok(self.saved())
        }

        async fn run_now(&self, _: &str) -> Result<Option<SyncView>, StoreError> {
            self.view.lock().unwrap().status.running = true;
            Ok(Some(self.view.lock().unwrap().clone()))
        }

        async fn remove_local(&self, _: &str) -> Result<SyncChange, StoreError> {
            let mut view = self.view.lock().unwrap();
            if view.settings.connected_at.is_some() {
                return Ok(SyncChange::Connected);
            }
            view.projects.clear();
            drop(view);
            Ok(self.saved())
        }
    }

    fn features(sync: &Arc<FakeSync>) -> FeatureRegistry {
        let extension = ExtensionDescription {
            id: "acme".into(),
            name: "Acme".into(),
            no_credential: false,
            shared: false,
        };
        FeatureRegistry::new(vec![Arc::new(TaskSyncFeature::new(sync.clone(), &extension, None, Vec::new()))])
    }

    async fn view(features: &FeatureRegistry) -> crate::feature::FeatureView {
        features.get("acme").await.unwrap().unwrap()
    }

    fn input(key: &str, value: &str) -> FieldInput {
        FieldInput { key: key.into(), value: Some(value.into()), values: None }
    }

    #[test]
    fn only_an_extension_that_needs_a_credential_reaches_outside_this_machine() {
        let crosses = |no_credential| {
            let extension =
                ExtensionDescription { id: "acme".into(), name: "Acme".into(), no_credential, shared: false };
            TaskSyncFeature::new(FakeSync::new(true, false), &extension, None, Vec::new()).description.crosses
        };
        assert!(crosses(false));
        assert!(!crosses(true));
    }

    #[test]
    fn a_shared_connector_says_that_a_delete_is_not_carried_out_there_and_whose_tasks_it_reads() {
        let reach = |shared| {
            let extension =
                ExtensionDescription { id: "acme".into(), name: "Acme".into(), no_credential: false, shared };
            let feature = TaskSyncFeature::new(FakeSync::new(true, false), &extension, None, Vec::new());
            format!("{:?}", feature.description.reach)
        };
        assert!(reach(false).contains("one you delete here is deleted at Acme"));
        assert!(reach(true).contains("not deleted at Acme") && !reach(true).contains("is deleted at Acme"));
        assert!(reach(true).contains("open tasks assigned to you or to nobody"));
    }

    #[tokio::test]
    async fn without_a_token_it_is_not_set_up_and_once_one_is_stored_it_switches_on_after_the_user_confirms()
    {
        let sync = FakeSync::new(false, false);
        let features = features(&sync);

        let first = view(&features).await;
        assert_eq!(first.description.name, "Acme");
        assert_eq!(first.detail.state.stage, Stage::NotSetUp);
        assert_eq!(first.detail.fields.len(), 1, "only the token until there is one");

        features.set_secret("acme", "token", "secret").await.unwrap();
        assert_eq!(view(&features).await.detail.state.stage, Stage::Ready);

        assert_eq!(
            features.switch("acme", true, false).await.unwrap(),
            FeatureChange::Refused(Refusal::ConfirmNeeded)
        );
        let FeatureChange::Changed(on) = features.switch("acme", true, true).await.unwrap() else { panic!() };
        assert!(on.detail.state.on && on.detail.state.confirmed);
    }

    #[tokio::test]
    async fn the_token_is_never_in_a_view_and_cannot_be_replaced_while_it_is_on() {
        let sync = FakeSync::new(true, true);
        let features = features(&sync);

        let token =
            view(&features).await.detail.fields.into_iter().find(|field| field.key == "token").unwrap();
        assert_eq!(token.kind, FieldKind::Secret(Some(SecretSource::Stored)));
        assert_eq!(token.value, None);
        assert!(token.locked.is_some());

        let FeatureChange::Refused(Refusal::Conflict { code, .. }) =
            features.set_secret("acme", "token", "other").await.unwrap()
        else {
            panic!()
        };
        assert_eq!(code, "connected");
    }

    #[tokio::test]
    async fn dropping_a_kept_project_asks_what_happens_to_its_tasks_and_the_answer_saves() {
        let sync = FakeSync::new(true, true);
        let features = features(&sync);
        let keep_home = FieldInput { key: "projects".into(), value: None, values: Some(vec!["p2".into()]) };

        let FeatureChange::Refused(Refusal::Question(question)) =
            features.save("acme", std::slice::from_ref(&keep_home)).await.unwrap()
        else {
            panic!()
        };
        assert_eq!(question.key, "unkept");
        assert!(question.text.starts_with("You stop keeping Work."), "{}", question.text);
        assert!(sync.saved.lock().unwrap().is_empty());

        features.save("acme", &[keep_home, input("unkept", "keep")]).await.unwrap();
        assert_eq!(*sync.saved.lock().unwrap(), [(Kept::Some(vec!["p2".into()]), 5, Some(Unkept::Keep))]);
    }

    #[tokio::test]
    async fn all_projects_keeps_every_project_and_an_interval_out_of_range_is_refused_by_its_key() {
        let sync = FakeSync::new(true, true);
        let features = features(&sync);
        let all = FieldInput { key: "projects".into(), value: None, values: Some(vec![ALL_PROJECTS.into()]) };

        features.save("acme", &[all, input("interval", "30")]).await.unwrap();
        assert_eq!(sync.saved.lock().unwrap()[0], (Kept::All, 30, None));

        let FeatureChange::Refused(Refusal::Invalid { key, .. }) =
            features.save("acme", &[input("interval", "0")]).await.unwrap()
        else {
            panic!()
        };
        assert_eq!(key, "interval");
    }

    #[tokio::test]
    async fn forget_setup_turns_it_off_and_removes_the_token() {
        let sync = FakeSync::new(true, true);
        let features = features(&sync);

        let FeatureChange::Changed(view) = features.act("acme", "forget", None).await.unwrap() else {
            panic!()
        };
        assert!(!view.detail.state.on);
        assert_eq!(view.detail.state.stage, Stage::NotSetUp);
    }

    #[tokio::test]
    async fn its_data_is_removed_only_while_it_is_off_and_the_setup_stays() {
        let sync = FakeSync::new(true, true);
        let features = features(&sync);

        let FeatureChange::Refused(Refusal::Conflict { code, .. }) =
            features.act("acme", "remove-data", None).await.unwrap()
        else {
            panic!()
        };
        assert_eq!(code, "connected");

        features.switch("acme", false, false).await.unwrap();
        let FeatureChange::Changed(view) = features.act("acme", "remove-data", None).await.unwrap() else {
            panic!()
        };
        assert_eq!(view.detail.state.stage, Stage::Ready, "the token stays");
        assert!(sync.view.lock().unwrap().projects.is_empty());
    }

    #[tokio::test]
    async fn connected_under_an_earlier_text_it_is_on_but_not_confirmed_and_says_why() {
        let sync = FakeSync::new(true, true);
        sync.view.lock().unwrap().settings.consent = None;
        let features = features(&sync);

        let state = view(&features).await.detail.state;
        assert!(state.on && !state.confirmed);
        assert!(state.problem.unwrap().starts_with("What Acme changes has grown"));
    }

    #[tokio::test]
    async fn an_extension_that_needs_an_account_takes_it_and_the_token_as_fields_of_one_form() {
        let sync = FakeSync::new(false, false);
        sync.view.lock().unwrap().account =
            vec![AccountValue { key: "site", label: "Site", note: "Where.", value: None }];
        let extension = sync.view.lock().unwrap().extension.clone();
        let feature = TaskSyncFeature::new(sync.clone(), &extension, None, Vec::new());
        let input =
            |key: &str, value: &str| FieldInput { key: key.into(), value: Some(value.into()), values: None };
        let kinds = |detail: &FeatureDetail| -> Vec<(String, FieldKind)> {
            detail.fields.iter().take(2).map(|field| (field.key.clone(), field.kind.clone())).collect()
        };
        let form = [("site".to_string(), FieldKind::Text), (TOKEN_KEY.to_string(), FieldKind::Password)];
        let before = feature.detail().await.unwrap();
        assert_eq!((kinds(&before), before.fields.len()), (form.to_vec(), 2));

        let mixed = [input("site", "one"), input(INTERVAL, "9")];
        assert!(matches!(feature.save(&mixed).await.unwrap(), Err(Refusal::Conflict { .. })));
        assert_eq!(sync.view.lock().unwrap().account[0].value, None);
        assert_eq!(feature.save(&[input("site", "one"), input(TOKEN_KEY, "t")]).await.unwrap(), Ok(()));

        let after = feature.detail().await.unwrap();
        assert_eq!(after.state.stage, Stage::Ready);
        assert_eq!((after.fields[0].value.as_deref(), after.fields[1].value.as_deref()), (Some("one"), None));
        assert!(after.fields[..2].iter().all(|field| field.locked.is_none()));
        feature.switch(true).await.unwrap().unwrap();
        assert!(feature.detail().await.unwrap().fields[..2].iter().all(|field| field.locked.is_some()));
    }
}
