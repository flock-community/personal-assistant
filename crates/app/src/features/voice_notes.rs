//! Voice notes as a Feature (ADR 0068, ADR 0069): Whisper on this laptop, its install, the chosen model and how long
//! it stays idle, over the `Transcription` and `HarnessSettings` ports that `/transcription` and `/harness` use too.
//! A built-in Feature that still lives in the composition root; it moves to a crate of its own later.

use std::sync::Arc;

use async_trait::async_trait;
use pa_application::feature::{
    Action, ActionPlace, Applies, Feature, FeatureDescription, FeatureDetail, FeatureGroup, FeatureState,
    Field, FieldInput, FieldKind, FieldOption, Media, Outcome, Reach, Refusal, Stage,
};
use pa_application::port::inbound::{
    HarnessSave, HarnessSettings, InstallOutcome, Transcription, TranscriptionView,
};
use pa_application::port::outbound::{InstallRefusal, InstallState, SpeechServerState, StoreError};
use pa_application::transcription::{SPEECH_MODELS, SpeechModel, speech_model};

pub const ID: &str = "voice-notes";

const MODEL: &str = "model";
const IDLE: &str = "idle_minutes";

/// The Feature's field key and the Harness Setting it saves.
const KEYS: [(&str, &str); 2] = [(MODEL, "transcription.model"), (IDLE, "transcription.idle_minutes")];

pub const ICON: Media = Media {
    name: "icon.svg",
    content_type: "image/svg+xml",
    bytes: include_bytes!("voice_notes/icon.svg"),
    caption: "",
};

pub struct VoiceNotesFeature {
    transcription: Arc<dyn Transcription>,
    harness: Arc<dyn HarnessSettings>,
    description: FeatureDescription,
}

impl VoiceNotesFeature {
    pub fn new(transcription: Arc<dyn Transcription>, harness: Arc<dyn HarnessSettings>) -> Self {
        let description = FeatureDescription {
            id: ID.into(),
            name: "Voice notes".into(),
            summary: "Whisper on this laptop turns speech into text: what you say into the message box, and the voice \
                      notes from the phone."
                .into(),
            group: FeatureGroup::Voice,
            overview: include_str!("voice_notes/overview.md").into(),
            surfaces: vec![
                "The microphone in the message box".into(),
                "Voice notes from the phone, transcribed on the laptop".into(),
            ],
            menu: Vec::new(),
            requires: Vec::new(),
            reach: vec![
                Reach::new("Local only", "Speech is turned into text on this laptop. The audio does not leave it."),
                Reach::new(
                    "Install",
                    "Gets whisper-server with the installer of this machine, such as Homebrew, and the chosen model from \
                     Hugging Face, checked by its size and SHA-256 before it is kept.",
                ),
            ],
            crosses: false,
            applies: Applies::Live,
            icon: Some(ICON),
            screenshots: Vec::new(),
        };
        Self { transcription, harness, description }
    }

    async fn save_harness(&self, values: Vec<(String, String)>) -> Result<Outcome, StoreError> {
        Ok(match self.harness.save(&values).await? {
            HarnessSave::Saved(_) => Ok(()),
            HarnessSave::Invalid(invalid) => Err(Refusal::Invalid {
                key: KEYS
                    .iter()
                    .find(|(_, harness)| *harness == invalid.key)
                    .map_or(invalid.key.clone(), |(field, _)| (*field).to_string()),
                reason: invalid.reason,
            }),
        })
    }
}

/// A size on disk in decimal units, as Hugging Face and Finder show it: 488 MB, 1.6 GB.
fn size(bytes: u64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let bytes = bytes as f64;
    if bytes >= 1e9 { format!("{:.1} GB", bytes / 1e9) } else { format!("{:.0} MB", bytes / 1e6) }
}

fn label(name: &str) -> &str {
    speech_model(name).map_or(name, |model| model.label)
}

fn installed(view: &TranscriptionView, model: &SpeechModel) -> bool {
    view.status.installed.iter().any(|name| name == model.name)
}

fn installing(view: &TranscriptionView) -> bool {
    matches!(view.status.install, InstallState::Program | InstallState::Model { .. })
}

fn stage(view: &TranscriptionView) -> Stage {
    let status = &view.status;
    if !status.configured {
        Stage::NotSetUp
    } else if installing(view) {
        Stage::Installing
    } else if status.server == SpeechServerState::Elsewhere {
        Stage::Ready
    } else if status.program.is_none() || !installed(view, view.settings.speech_model()) {
        Stage::NotInstalled
    } else {
        Stage::Ready
    }
}

/// What the Whisper server is doing, in one or two sentences.
fn server_line(view: &TranscriptionView) -> String {
    let settings = &view.settings;
    match &view.status.server {
        SpeechServerState::Elsewhere => {
            "Another program runs the Whisper server, such as make whisper. It keeps its memory until you stop it there."
                .into()
        }
        _ if !settings.enabled => "Off. The Whisper server does not run and uses no memory.".into(),
        SpeechServerState::Loading { model } => format!("Loading {}.", label(model)),
        SpeechServerState::Running { model } => {
            let memory = speech_model(model)
                .map_or(" It holds its model in memory,".to_string(), |m| format!(" It holds about {} of memory,", size(m.bytes)));
            match settings.idle_minutes {
                0 => format!("Transcribing with {}.{memory} and stops when it is done.", label(model)),
                1 => format!("Running with {}.{memory} and stops after 1 minute with nothing to transcribe.", label(model)),
                minutes => format!(
                    "Running with {}.{memory} and stops after {minutes} minutes with nothing to transcribe.",
                    label(model)
                ),
            }
        }
        SpeechServerState::Stopped => {
            "Not running, so it uses no memory. It starts when there is speech to transcribe.".into()
        }
    }
}

/// The install's progress in words, or None while none runs.
fn install_line(view: &TranscriptionView) -> Option<String> {
    match &view.status.install {
        InstallState::Program => Some(match &view.status.installer {
            Some(installer) => {
                format!("Installing whisper-server with {installer}. This takes a few minutes.")
            }
            None => "Installing whisper-server. This takes a few minutes.".into(),
        }),
        InstallState::Model { model, done, total } => {
            let percent = if *total > 0 { done * 100 / total } else { 0 };
            Some(format!("Downloading {}: {percent}% ({} of {}).", label(model), size(*done), size(*total)))
        }
        InstallState::Idle | InstallState::Failed(_) => None,
    }
}

/// The label of the install, or None when everything the chosen model needs is here.
fn install_label(view: &TranscriptionView) -> Option<String> {
    let model = view.settings.speech_model();
    let need_model = !installed(view, model);
    match (view.status.program.is_none(), need_model) {
        (true, true) => Some(format!("Install whisper-server and {} ({})", model.label, size(model.bytes))),
        (true, false) => Some("Install whisper-server".into()),
        (false, true) => Some(format!("Download {} ({})", model.label, size(model.bytes))),
        (false, false) => None,
    }
}

fn state(view: &TranscriptionView) -> FeatureState {
    let mut state = FeatureState::new(stage(view), view.settings.enabled);
    state.busy = installing(view) || matches!(view.status.server, SpeechServerState::Loading { .. });
    if view.status.configured {
        state.status = Some(install_line(view).unwrap_or_else(|| server_line(view)));
    }
    state.problem = if view.status.configured {
        match &view.status.install {
            InstallState::Failed(why) => Some(format!("The last install stopped: {why}")),
            _ => None,
        }
    } else {
        Some(
            "transcription.base_url is empty in the configuration, so the laptop does not transcribe.".into(),
        )
    };
    state
}

fn fields(view: &TranscriptionView) -> Vec<Field> {
    let status = &view.status;
    let program = match (&status.program, &status.installer) {
        (Some(path), _) => path.clone(),
        (None, Some(installer)) => format!("Not installed. Install gets it with {installer}."),
        (None, None) => {
            "Not installed, and the laptop cannot install it here. Install whisper.cpp yourself.".into()
        }
    };
    let mut fields = vec![Field::new("program", "whisper-server", FieldKind::Fixed).value(program)];
    if !status.configured {
        return fields;
    }
    let options = SPEECH_MODELS
        .iter()
        .map(|model| {
            let here = if installed(view, model) { "On the laptop." } else { "Not downloaded." };
            FieldOption::new(model.name, model.label)
                .meta(size(model.bytes))
                .note(format!("{} {here}", model.note))
        })
        .collect();
    fields.insert(
        0,
        Field::new(MODEL, "Model", FieldKind::Choice).options(options).value(view.settings.model.clone()),
    );
    fields.insert(
        1,
        Field::new(IDLE, "Stop Whisper after", FieldKind::Number { min: 0, max: 1440, unit: Some("minutes".into()) })
            .value(view.settings.idle_minutes.to_string())
            .note(
                "With nothing to transcribe for this long, the server stops and its memory is free. 0 stops it as soon as \
                 each transcription is done; the next one loads the model again, in about a second.",
            ),
    );
    fields
}

fn actions(view: &TranscriptionView) -> Vec<Action> {
    let status = &view.status;
    let busy = installing(view);
    let mut actions = Vec::new();
    if status.configured
        && let Some(label) = install_label(view)
    {
        actions.push(
            Action::new("install", label, ActionPlace::Settings)
                .primary()
                .enabled(!busy && (status.program.is_some() || status.installer.is_some()))
                .note("The model comes from Hugging Face; the backend checks the file before it keeps it."),
        );
    }
    for model in SPEECH_MODELS.iter().filter(|model| installed(view, model)) {
        actions.push(
            Action::new("remove-model", format!("Remove {}", model.label), ActionPlace::Remove)
                .argument(model.name)
                .note(format!("Frees {} on the laptop. Download it again to use it.", size(model.bytes)))
                .confirm(format!(
                    "Remove {} ({}) from the laptop? Download it again to use it.",
                    model.label,
                    size(model.bytes)
                ))
                .enabled(!busy),
        );
    }
    actions.push(
        Action::new("forget", "Forget setup", ActionPlace::Remove)
            .note("Switches it off and puts the model and the idle time back to the configuration.")
            .confirm(
                "Forget the setup of Voice notes? It is switched off, and the model and the idle time go back to the \
                 configuration. Downloaded models stay.",
            ),
    );
    actions
}

#[async_trait]
impl Feature for VoiceNotesFeature {
    fn description(&self) -> &FeatureDescription {
        &self.description
    }

    async fn detail(&self) -> Result<FeatureDetail, StoreError> {
        let view = self.transcription.view().await;
        Ok(FeatureDetail { state: state(&view), fields: fields(&view), actions: actions(&view) })
    }

    async fn switch(&self, on: bool) -> Result<Outcome, StoreError> {
        self.save_harness(vec![("transcription.enabled".into(), on.to_string())]).await
    }

    async fn save(&self, inputs: &[FieldInput]) -> Result<Outcome, StoreError> {
        let mut values = Vec::new();
        for input in inputs {
            let Some((_, key)) = KEYS.iter().find(|(field, _)| *field == input.key) else {
                return Ok(Err(Refusal::UnknownField(input.key.clone())));
            };
            values.push(((*key).to_string(), input.value.clone().unwrap_or_default().trim().to_string()));
        }
        if values.is_empty() {
            return Ok(Ok(()));
        }
        self.save_harness(values).await
    }

    async fn set_secret(&self, key: &str, _: &str) -> Result<Outcome, StoreError> {
        Ok(Err(Refusal::UnknownField(key.into())))
    }

    async fn remove_secret(&self, key: &str) -> Result<Outcome, StoreError> {
        Ok(Err(Refusal::UnknownField(key.into())))
    }

    async fn act(&self, action: &str, argument: Option<&str>) -> Result<Outcome, StoreError> {
        match action {
            "install" => Ok(match self.transcription.install().await {
                InstallOutcome::Started(_) => Ok(()),
                InstallOutcome::Refused(InstallRefusal::Running) => Err(Refusal::Conflict {
                    code: "install-running".into(),
                    reason: "An install is already running.".into(),
                }),
                InstallOutcome::Refused(InstallRefusal::NotConfigured) => Err(Refusal::Conflict {
                    code: "transcription-unconfigured".into(),
                    reason: "transcription.base_url is empty or not on this machine.".into(),
                }),
            }),
            "remove-model" => Ok(match self.transcription.remove(argument.unwrap_or_default()).await? {
                Some(_) => Ok(()),
                None => Err(Refusal::Invalid { key: MODEL.into(), reason: "No model has that name.".into() }),
            }),
            "forget" => {
                let defaults = self.harness.view().await.defaults.settings.transcription;
                self.save_harness(vec![
                    ("transcription.enabled".into(), "false".into()),
                    ("transcription.model".into(), defaults.model),
                    ("transcription.idle_minutes".into(), defaults.idle_minutes.to_string()),
                ])
                .await
            }
            _ => Ok(Err(Refusal::UnknownAction)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use pa_application::harness::{Harness, InvalidSetting};
    use pa_application::port::inbound::HarnessView;
    use pa_application::port::outbound::SpeechStatus;
    use pa_application::settings::Settings;
    use pa_application::transcription::TranscriptionSettings;

    use super::*;

    struct Fakes {
        view: Mutex<TranscriptionView>,
        saved: Mutex<Vec<Vec<(String, String)>>>,
        installs: Mutex<usize>,
    }

    impl Fakes {
        fn new(program: Option<&str>, installed: &[&str]) -> Arc<Self> {
            Arc::new(Self {
                view: Mutex::new(TranscriptionView {
                    settings: TranscriptionSettings::default(),
                    status: SpeechStatus {
                        configured: true,
                        program: program.map(Into::into),
                        installer: Some("Homebrew".into()),
                        installed: installed.iter().map(ToString::to_string).collect(),
                        server: SpeechServerState::Stopped,
                        install: InstallState::Idle,
                    },
                }),
                saved: Mutex::new(Vec::new()),
                installs: Mutex::new(0),
            })
        }

        fn feature(self: &Arc<Self>) -> VoiceNotesFeature {
            VoiceNotesFeature::new(self.clone(), self.clone())
        }
    }

    #[async_trait]
    impl Transcription for Fakes {
        async fn view(&self) -> TranscriptionView {
            self.view.lock().unwrap().clone()
        }

        async fn install(&self) -> InstallOutcome {
            *self.installs.lock().unwrap() += 1;
            let mut view = self.view.lock().unwrap();
            view.status.install = InstallState::Program;
            InstallOutcome::Started(Box::new(view.clone()))
        }

        async fn remove(&self, model: &str) -> Result<Option<TranscriptionView>, StoreError> {
            let mut view = self.view.lock().unwrap();
            if speech_model(model).is_none() {
                return Ok(None);
            }
            view.status.installed.retain(|name| name != model);
            Ok(Some(view.clone()))
        }

        async fn transcribe(
            &self,
            _: Vec<u8>,
        ) -> Result<String, pa_application::port::outbound::TranscriptionError> {
            Ok(String::new())
        }
    }

    #[async_trait]
    impl HarnessSettings for Fakes {
        async fn view(&self) -> HarnessView {
            let harness = Harness::over(Settings::default());
            HarnessView {
                saved: harness.clone(),
                defaults: harness,
                overridden: Vec::new(),
                restart_pending: Vec::new(),
                fixed: Vec::new(),
                secrets: Vec::new(),
                unreachable: Vec::new(),
            }
        }

        async fn save(&self, values: &[(String, String)]) -> Result<HarnessSave, StoreError> {
            if let Some((key, _)) =
                values.iter().find(|(key, value)| key == "transcription.idle_minutes" && value == "9999")
            {
                return Ok(HarnessSave::Invalid(InvalidSetting {
                    key: key.clone(),
                    reason: "from 0 to 1440".into(),
                }));
            }
            self.saved.lock().unwrap().push(values.to_vec());
            {
                let mut view = self.view.lock().unwrap();
                for (key, value) in values {
                    match key.as_str() {
                        "transcription.enabled" => view.settings.enabled = value == "true",
                        "transcription.model" => view.settings.model.clone_from(value),
                        "transcription.idle_minutes" => view.settings.idle_minutes = value.parse().unwrap(),
                        _ => {}
                    }
                }
            }
            Ok(HarnessSave::Saved(Box::new(HarnessSettings::view(self).await)))
        }

        async fn reset(&self) -> Result<HarnessView, StoreError> {
            Ok(HarnessSettings::view(self).await)
        }
    }

    #[tokio::test]
    async fn without_the_program_or_the_chosen_model_it_is_not_installed_and_offers_one_install_for_both() {
        let fakes = Fakes::new(None, &[]);
        let detail = fakes.feature().detail().await.unwrap();

        assert_eq!(detail.state.stage, Stage::NotInstalled);
        let install = detail.actions.iter().find(|action| action.id == "install").unwrap();
        assert_eq!(install.label, "Install whisper-server and Large v3 turbo (1.6 GB)");
        assert!(install.primary && install.enabled);

        fakes.feature().act("install", None).await.unwrap().unwrap();
        assert_eq!(*fakes.installs.lock().unwrap(), 1);
        let detail = fakes.feature().detail().await.unwrap();
        assert_eq!(detail.state.stage, Stage::Installing);
        assert!(detail.state.busy);
        assert_eq!(
            detail.state.status.as_deref(),
            Some("Installing whisper-server with Homebrew. This takes a few minutes.")
        );
    }

    #[tokio::test]
    async fn with_the_program_and_the_chosen_model_it_is_ready_and_each_downloaded_model_can_be_removed() {
        let fakes = Fakes::new(Some("/opt/homebrew/bin/whisper-server"), &["small", "large-v3-turbo"]);
        let detail = fakes.feature().detail().await.unwrap();

        assert_eq!(detail.state.stage, Stage::Ready);
        assert!(detail.actions.iter().all(|action| action.id != "install"));
        let removals: Vec<_> = detail
            .actions
            .iter()
            .filter(|action| action.id == "remove-model")
            .map(|action| action.argument.clone().unwrap())
            .collect();
        assert_eq!(removals, ["small", "large-v3-turbo"]);

        fakes.feature().act("remove-model", Some("small")).await.unwrap().unwrap();
        assert_eq!(fakes.view.lock().unwrap().status.installed, ["large-v3-turbo"]);
    }

    #[tokio::test]
    async fn the_switch_the_model_and_the_idle_time_are_harness_settings_and_a_refusal_names_the_field() {
        let fakes = Fakes::new(Some("/usr/bin/whisper-server"), &["large-v3-turbo"]);
        let feature = fakes.feature();

        feature.switch(false).await.unwrap().unwrap();
        let input =
            |key: &str, value: &str| FieldInput { key: key.into(), value: Some(value.into()), values: None };
        feature.save(&[input("model", "small"), input("idle_minutes", "5")]).await.unwrap().unwrap();
        assert_eq!(
            *fakes.saved.lock().unwrap(),
            [
                vec![("transcription.enabled".to_string(), "false".to_string())],
                vec![
                    ("transcription.model".to_string(), "small".to_string()),
                    ("transcription.idle_minutes".to_string(), "5".to_string())
                ],
            ]
        );

        assert_eq!(
            feature.save(&[input("idle_minutes", "9999")]).await.unwrap(),
            Err(Refusal::Invalid { key: "idle_minutes".into(), reason: "from 0 to 1440".into() })
        );
        assert_eq!(
            feature.save(&[input("language", "nl")]).await.unwrap(),
            Err(Refusal::UnknownField("language".into()))
        );
    }

    #[tokio::test]
    async fn without_a_server_address_it_is_not_set_up_and_says_why() {
        let fakes = Fakes::new(None, &[]);
        fakes.view.lock().unwrap().status.configured = false;
        let detail = fakes.feature().detail().await.unwrap();

        assert_eq!(detail.state.stage, Stage::NotSetUp);
        assert!(detail.state.problem.unwrap().starts_with("transcription.base_url is empty"));
        assert!(detail.actions.iter().all(|action| action.id != "install"));
    }
}
