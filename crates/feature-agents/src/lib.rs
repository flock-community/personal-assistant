//! Agents as a Feature (ADR 0103): the folders the user listed for them and the model of Pi, kept in the Feature's own
//! storage, and the programs themselves in `work`. The model reaches none of the controls.

mod stream;
mod work;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use async_trait::async_trait;
use pa_application::feature::{
    Action, ActionPlace, Applies, Feature, FeatureDescription, FeatureDetail, FeatureGroup, FeatureState,
    Field, FieldInput, FieldKind, Media, Outcome, Reach, Refusal, Stage,
};
use pa_application::port::outbound::{Agents, Changes, ExtensionStorage, OnStep, StoreError};
use pa_domain::delegation::{Agent, Delegation};
use serde::{Deserialize, Serialize};

use work::Workshop;

/// Whose storage holds the folders, and the Feature's id.
pub const ID: &str = "agents";

const STATE: &str = "state";
const FOLDER: &str = "folder";
const PI_MODEL: &str = "pi-model";
const FOLDERS: &str = "Folders";
const PI: &str = "Pi";

/// The variables of the backend an agent gets. The rest stays here: they hold the secrets of the Connectors. SSH_AUTH_SOCK
/// is left out on purpose, so an agent does not push with the user's keys.
const PASSED_ON: [&str; 14] = [
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "LANG",
    "LC_ALL",
    "TMPDIR",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    // The agents' own sign-in and settings.
    "ANTHROPIC_API_KEY",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CONFIG_DIR",
    "PI_CODING_AGENT_DIR",
    "NODE_EXTRA_CA_CERTS",
];

/// Under the home folder: where the installers of the agents and of Node put programs.
const INSTALLERS: [&str; 7] = [
    ".local/bin",
    ".claude/local",
    ".bun/bin",
    ".npm-global/bin",
    ".volta/bin",
    "Library/pnpm",
    ".local/share/mise/shims",
];

/// What is stored, as one JSON value.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Settings {
    on: bool,
    confirmed: bool,
    folders: Vec<String>,
    pi_model: Option<String>,
}

pub struct AgentsFeature {
    description: FeatureDescription,
    storage: ExtensionStorage,
    workshop: Workshop,
    home: Option<PathBuf>,
    settings: Mutex<Settings>,
}

fn invalid(key: &str, reason: impl Into<String>) -> Refusal {
    Refusal::Invalid { key: key.into(), reason: reason.into() }
}

impl AgentsFeature {
    /// `search_path` is where the programs are looked for, `variables` the backend's environment, of which an agent gets
    /// only [`PASSED_ON`], and `copies` the folder for the working copies.
    pub fn new(
        storage: ExtensionStorage,
        mut search_path: Vec<PathBuf>,
        variable: impl Fn(&str) -> Option<String>,
        copies: PathBuf,
    ) -> Result<Self, StoreError> {
        // A stored value that cannot be read lists no folder, so no agent can start.
        let settings =
            storage.get(STATE)?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        let environment: HashMap<String, String> =
            PASSED_ON.iter().filter_map(|name| Some((name.to_string(), variable(name)?))).collect();
        let home: Option<PathBuf> = environment.get("HOME").map(Into::into);
        // Where their own installers put them, which the PATH of a program that launchd started leaves out.
        if let Some(home) = &home {
            search_path.extend(INSTALLERS.map(|dir| home.join(dir)));
            // Each version of Node has a folder of its own under nvm.
            let versions = std::fs::read_dir(home.join(".nvm/versions/node")).into_iter().flatten().flatten();
            search_path.extend(versions.map(|version| version.path().join("bin")));
        }
        Ok(Self {
            description: description(),
            storage,
            workshop: Workshop::new(search_path, environment, copies),
            home,
            settings: Mutex::new(settings),
        })
    }

    fn settings(&self) -> Settings {
        self.settings.lock().expect("the lock is not poisoned").clone()
    }

    fn change(&self, change: impl FnOnce(&mut Settings)) -> Result<Outcome, StoreError> {
        let mut settings = self.settings.lock().expect("the lock is not poisoned");
        let mut next = settings.clone();
        change(&mut next);
        self.storage.set(STATE, &serde_json::to_string(&next).expect("the settings serialise"))?;
        *settings = next;
        Ok(Ok(()))
    }

    /// The top of the git repository at `entered`, as a full path without links.
    async fn checked_folder(&self, entered: &str) -> Result<String, String> {
        let entered = entered.trim();
        let path = match (entered.strip_prefix('~'), &self.home) {
            (Some(rest), Some(home)) => home.join(rest.trim_start_matches('/')),
            _ => entered.into(),
        };
        if !path.is_absolute() {
            return Err("Enter a full path, such as ~/repos/my-project.".into());
        }
        let Some(path) = path.canonicalize().ok().filter(|path| path.is_dir()) else {
            return Err("There is no folder at this path.".into());
        };
        let top = self.workshop.repository(&path).await;
        if top.as_deref() != Some(path.as_path()) {
            return Err(match top {
                Some(top) => format!("Enter the top folder of the git repository: {}", top.display()),
                None => "This folder is not a git repository with a commit, so an agent cannot work on a branch of it.".into(),
            });
        }
        path.to_str().map(Into::into).ok_or_else(|| "This path cannot be used.".into())
    }
}

fn description() -> FeatureDescription {
    FeatureDescription {
        id: ID.into(),
        name: "Agents".into(),
        summary: "Hands work in your code folders to Pi or Claude Code, after you approve the exact brief."
            .into(),
        group: FeatureGroup::Connectors,
        overview: include_str!("../feature/overview.md").into(),
        surfaces: vec![
            "The Agents view".into(),
            "Work handed over from a conversation, each time with your Approval".into(),
        ],
        requires: Vec::new(),
        reach: vec![
            Reach::new("Sends", "Each brief you approve, to the agent and the provider of its model."),
            Reach::new(
                "Reads",
                "An agent runs with your rights on this computer. It can read any file you can, and send it to the \
                 provider of its model. The assistant does not limit this.",
            ),
            Reach::new("Changes", "Files in a copy of the folder, on a git branch of its own."),
        ],
        crosses: true,
        applies: Applies::Live,
        icon: Some(Media {
            name: "icon.svg",
            content_type: "image/svg+xml",
            bytes: include_bytes!("../feature/icon.svg"),
            caption: "",
        }),
        screenshots: Vec::new(),
    }
}

#[async_trait]
impl Feature for AgentsFeature {
    fn description(&self) -> &FeatureDescription {
        &self.description
    }

    async fn detail(&self) -> Result<FeatureDetail, StoreError> {
        let Settings { on, confirmed, folders, pi_model } = self.settings();
        let installed = self.installed();
        let stage = match (installed.is_empty(), folders.is_empty()) {
            (true, _) => Stage::NotInstalled,
            (_, true) => Stage::NotSetUp,
            _ => Stage::Ready,
        };
        let mut state = FeatureState { confirmed, ..FeatureState::new(stage, on) };
        state.status = match stage {
            Stage::NotInstalled => Some(
                "Needs pi or claude on this computer. Install one of them, then open this page again.".into(),
            ),
            Stage::NotSetUp => Some("Needs a folder. Add one under Settings.".into()),
            _ => None,
        };
        let found = Agent::ALL.map(|agent| {
            let here = if installed.contains(&agent) { "installed" } else { "not found" };
            format!("{}: {here}", agent.name())
        });
        let mut fields = vec![Field::new("found", "Agents", FieldKind::Fixed).value(found.join(" · ")).note(
            "You choose one for each piece of work: in the Agents view, or by its name in a conversation.",
        )];
        fields.push(
            Field::new(FOLDER, "Add a folder", FieldKind::Path)
                .note("The top folder of a git repository, such as ~/repos/my-project.")
                .section(FOLDERS),
        );
        fields.push(
            Field::new(PI_MODEL, "Model", FieldKind::Text)
                .value(pi_model.unwrap_or_default())
                .note("As Pi names it, such as provider/model. Empty: the model Pi uses by default.")
                .section(PI),
        );
        let actions = folders
            .iter()
            .map(|folder| {
                Action::new("remove-folder", format!("Remove {folder}"), ActionPlace::Settings)
                    .argument(folder)
                    .note("Agents no longer work there. The folder and the branches in it stay.")
                    .section(FOLDERS)
            })
            .collect();
        Ok(FeatureDetail { state, fields, actions })
    }

    async fn switch(&self, on: bool) -> Result<Outcome, StoreError> {
        self.change(|settings| {
            settings.on = on;
            settings.confirmed |= on;
        })
    }

    async fn save(&self, inputs: &[FieldInput]) -> Result<Outcome, StoreError> {
        let mut folder = None;
        let mut model = None;
        for input in inputs {
            let value = input.value.as_deref().unwrap_or_default().trim();
            match input.key.as_str() {
                FOLDER => match self.checked_folder(value).await {
                    Ok(path) => folder = Some(path),
                    Err(reason) => return Ok(Err(invalid(FOLDER, reason))),
                },
                // It becomes an argument of the program, so it may not look like an option.
                PI_MODEL if value.starts_with('-') || value.chars().any(char::is_whitespace) => {
                    return Ok(Err(invalid(PI_MODEL, "Enter the name of one model.")));
                }
                PI_MODEL => model = Some(value.to_string()),
                key => return Ok(Err(Refusal::UnknownField(key.into()))),
            }
        }
        self.change(|settings| {
            if let Some(folder) = folder.filter(|folder| !settings.folders.contains(folder)) {
                settings.folders.push(folder);
            }
            if let Some(model) = model {
                settings.pi_model = Some(model).filter(|model| !model.is_empty());
            }
        })
    }

    async fn set_secret(&self, key: &str, _: &str) -> Result<Outcome, StoreError> {
        Ok(Err(Refusal::UnknownField(key.into())))
    }

    async fn remove_secret(&self, key: &str) -> Result<Outcome, StoreError> {
        Ok(Err(Refusal::UnknownField(key.into())))
    }

    async fn act(&self, action: &str, argument: Option<&str>) -> Result<Outcome, StoreError> {
        match (action, argument) {
            ("remove-folder", Some(folder)) if self.settings().folders.iter().any(|f| f == folder) => {
                self.change(|settings| {
                    settings.folders.retain(|listed| listed != folder);
                    // Another folder is another reach: switching on asks for the confirmation again.
                    if settings.folders.is_empty() {
                        (settings.on, settings.confirmed) = (false, false);
                    }
                })
            }
            _ => Ok(Err(Refusal::UnknownAction)),
        }
    }
}

#[async_trait]
impl Agents for AgentsFeature {
    fn on(&self) -> bool {
        self.settings().on
    }

    fn installed(&self) -> Vec<Agent> {
        Agent::ALL.into_iter().filter(|agent| self.workshop.program(agent.id()).is_some()).collect()
    }

    fn folders(&self) -> Vec<String> {
        self.settings().folders
    }

    async fn work(&self, delegation: &Delegation, on_step: OnStep<'_>) -> Result<String, String> {
        let (Some(agent), Some(folder)) = (delegation.agent, &delegation.folder) else {
            return Err("It had no agent or no folder.".into());
        };
        let model = self.settings().pi_model;
        self.workshop.work(delegation, agent, Path::new(folder), model.as_deref(), on_step).await
    }

    async fn collect(&self, delegation: &Delegation) -> Changes {
        match &delegation.folder {
            Some(folder) => self.workshop.collect(delegation, Path::new(folder)).await,
            None => Changes::default(),
        }
    }
}
