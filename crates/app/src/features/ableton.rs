//! Ableton Live as a Feature (ADR 0077): the assistant prepares a set in the Live on this machine. Its install puts a
//! Remote Script into Live's User Library, its setup is the user choosing that script as a Control Surface in Live,
//! and its switch is kept in the Feature's own storage and applies at once.

use std::sync::Arc;

use async_trait::async_trait;
use pa_adapters::outbound::ableton::{AbletonLive, CONTROL_SURFACE, ScriptState};
use pa_application::feature::{
    Action, ActionPlace, Applies, Feature, FeatureDescription, FeatureDetail, FeatureGroup, FeatureState,
    Field, FieldInput, FieldKind, Media, Outcome, Reach, Refusal, Stage,
};
use pa_application::port::outbound::{ExtensionStorage, ExtensionStore, StoreError};

pub const ID: &str = "ableton";

const ON: &str = "on";
/// Live answered once, so the user chose the Control Surface: the Feature stays set up while Live is closed. Kept at
/// Live's first answer, whether this page, `ableton_library` or `ableton_prepare` asked.
const LINKED: &str = "linked";

/// The switch as the user left it, read when the backend starts.
pub fn switched_on(store: &Arc<dyn ExtensionStore>) -> Result<bool, StoreError> {
    Ok(ExtensionStorage::new(store.clone(), ID).get(ON)?.as_deref() == Some("true"))
}

pub struct AbletonFeature {
    live: Arc<AbletonLive>,
    storage: ExtensionStorage,
    description: FeatureDescription,
}

impl AbletonFeature {
    pub fn new(live: Arc<AbletonLive>, store: Arc<dyn ExtensionStore>) -> Self {
        let description = FeatureDescription {
            id: ID.into(),
            name: "Ableton Live".into(),
            summary: "Prepares a set in Ableton Live for the music you want to make, after an Approval that shows the plan."
                .into(),
            group: FeatureGroup::Local,
            overview: include_str!("ableton/overview.md").into(),
            surfaces: vec!["Preparing a set in a conversation, after an Approval that shows the plan".into()],
            requires: Vec::new(),
            reach: vec![
                Reach::new(
                    "Reads",
                    "The names of the instruments, drum kits and audio effects in Live's library, and the tempo and the track names of the set that is open.",
                ),
                Reach::new(
                    "Changes",
                    "The set that is open in Live: it sets the tempo and adds tracks with devices. It removes nothing, and each plan asks for an Approval.",
                ),
                Reach::new("Starts", "Live, when it is not running and you approved a plan."),
                Reach::new(
                    "Installs",
                    "A Remote Script in Live's User Library. It listens on this machine only, and any program on this machine can reach it while Live runs.",
                ),
            ],
            crosses: false,
            applies: Applies::Live,
            icon: Some(Media {
                name: "icon.svg",
                content_type: "image/svg+xml",
                bytes: include_bytes!("ableton/icon.svg"),
                caption: "",
            }),
            screenshots: vec![Media {
                name: "control-surface.gif",
                content_type: "image/gif",
                bytes: include_bytes!("ableton/control-surface.gif"),
                caption: "Choosing PersonalAssistant as a Control Surface in Live's settings.",
            }],
        };
        let storage = ExtensionStorage::new(store, ID);
        let linked = storage.clone();
        live.on_first_answer(Box::new(move || {
            if linked.set(LINKED, "true").is_err() {
                tracing::warn!("could not keep that Ableton Live answered");
            }
        }));
        Self { live, storage, description }
    }

    fn refused(reason: &str) -> Outcome {
        Err(Refusal::Conflict { code: "ableton".into(), reason: reason.into() })
    }
}

fn shown(path: Option<&std::path::PathBuf>) -> String {
    path.map_or("Not found on this machine".into(), |path| path.display().to_string())
}

#[async_trait]
impl Feature for AbletonFeature {
    fn description(&self) -> &FeatureDescription {
        &self.description
    }

    async fn detail(&self) -> Result<FeatureDetail, StoreError> {
        let setup = self.live.setup();
        let script = self.live.script();
        let answers = self.live.answers().await;
        let linked = self.storage.get(LINKED)?.is_some();
        let outdated = answers.as_ref().is_some_and(|live| live.script_outdated);
        let stage = match script {
            ScriptState::Missing => Stage::NotInstalled,
            _ if linked => Stage::Ready,
            _ => Stage::NotSetUp,
        };
        let mut state = FeatureState::new(stage, self.live.on());
        // While the user sets it up in Live, the page reads again soon, so it turns ready when Live answers.
        state.busy = stage == Stage::NotSetUp;
        if setup.user_library.is_none() {
            state.problem =
                Some("Live's User Library was not found. Set ableton.user_library in config.toml.".into());
        }
        state.status = Some(match (stage, &answers) {
            (Stage::NotInstalled | Stage::Installing, _) => {
                "Install the Remote Script, then choose it in Live.".into()
            }
            (Stage::NotSetUp, _) => format!(
                "Start Live, open its Settings, then Link, Tempo & MIDI, and choose {CONTROL_SURFACE} as a Control Surface. The Overview shows how."
            ),
            (Stage::Ready, Some(_)) if outdated => format!(
                "Live runs an older Remote Script. {}lose Live and start it again.",
                if script == ScriptState::Current { "C" } else { "Update the Remote Script, then c" }
            ),
            (Stage::Ready, Some(live)) => format!("Live {} answers.", live.live),
            (Stage::Ready, None) => {
                "Live is not running. The assistant starts it when it prepares a set.".into()
            }
        });
        let fields = vec![
            Field::new("program", "Live", FieldKind::Fixed).value(shown(setup.program.as_ref())).note(
                "The program the assistant starts. Set ableton.program in config.toml for another one.",
            ),
            Field::new("user_library", "User Library", FieldKind::Fixed)
                .value(shown(setup.user_library.as_ref()))
                .note("Where the Remote Script is installed."),
        ];
        let mut install = Action::new(
            "install",
            if script == ScriptState::Outdated {
                "Update the Remote Script"
            } else {
                "Install the Remote Script"
            },
            ActionPlace::Settings,
        )
        .enabled(setup.user_library.is_some() && script != ScriptState::Current)
        .note("Writes one file into Live's User Library. Live loads it when it starts.");
        if script != ScriptState::Current {
            install = install.primary();
        }
        let mut start = Action::new("start", "Start Live", ActionPlace::Settings)
            .enabled(setup.program.is_some() && answers.is_none());
        if stage == Stage::NotSetUp && answers.is_none() {
            start = start.primary();
        }
        let actions = vec![
            install,
            start,
            Action::new("uninstall", "Uninstall", ActionPlace::Remove)
                .enabled(script != ScriptState::Missing)
                .note("Removes the Remote Script from Live's User Library. A Live that runs keeps it until you close it.")
                .confirm("Remove the Remote Script from Live's User Library?"),
            Action::new("forget", "Forget setup", ActionPlace::Remove)
                .enabled(linked)
                .note("Forgets that Live answered, and turns the Feature off.")
                .confirm("Forget the setup of Ableton Live? Your sets stay as they are."),
        ];
        Ok(FeatureDetail { state, fields, actions })
    }

    async fn switch(&self, on: bool) -> Result<Outcome, StoreError> {
        self.storage.set(ON, if on { "true" } else { "false" })?;
        self.live.set_on(on);
        Ok(Ok(()))
    }

    async fn save(&self, inputs: &[FieldInput]) -> Result<Outcome, StoreError> {
        Ok(match inputs.first() {
            Some(input) => Err(Refusal::UnknownField(input.key.clone())),
            None => Ok(()),
        })
    }

    async fn set_secret(&self, key: &str, _: &str) -> Result<Outcome, StoreError> {
        Ok(Err(Refusal::UnknownField(key.into())))
    }

    async fn remove_secret(&self, key: &str) -> Result<Outcome, StoreError> {
        Ok(Err(Refusal::UnknownField(key.into())))
    }

    async fn act(&self, action: &str, _: Option<&str>) -> Result<Outcome, StoreError> {
        Ok(match action {
            "install" => self.live.install_script().or_else(Self::refused),
            "start" => self.live.start().or_else(Self::refused),
            "uninstall" if self.live.on() => Self::refused("Turn the Feature off first."),
            "uninstall" => self.live.remove_script().or_else(Self::refused),
            "forget" => {
                self.storage.remove(LINKED)?;
                self.live.forget_answer();
                self.storage.remove(ON)?;
                self.live.set_on(false);
                Ok(())
            }
            _ => Err(Refusal::UnknownAction),
        })
    }
}
