//! The Vault as a Feature (ADR 0037, ADR 0069): the user's folder of notes, chosen over the `VaultSettings` port that
//! `/vault` uses too, with its switch as a Harness Setting. Off keeps the choice.

use std::sync::Arc;

use async_trait::async_trait;
use pa_application::feature::{
    Action, ActionPlace, Applies, Feature, FeatureDescription, FeatureDetail, FeatureGroup, FeatureState,
    Field, FieldInput, FieldKind, Media, Outcome, Reach, Refusal, Stage,
};
use pa_application::port::inbound::{
    HarnessSave, HarnessSettings, VaultChange, VaultRefusal, VaultSettings, VaultSource,
};
use pa_application::port::outbound::StoreError;

pub const ID: &str = "vault";

const SWITCH: &str = "vault.enabled";
const PATH: &str = "path";
const WRITABLE: &str = "writable_folder";

pub struct VaultFeature {
    vault: Arc<dyn VaultSettings>,
    harness: Arc<dyn HarnessSettings>,
    description: FeatureDescription,
}

impl VaultFeature {
    pub fn new(vault: Arc<dyn VaultSettings>, harness: Arc<dyn HarnessSettings>) -> Self {
        let description = FeatureDescription {
            id: ID.into(),
            name: "Vault".into(),
            summary: "Your own folder of notes: the assistant searches and reads it, and writes only in its own folder."
                .into(),
            group: FeatureGroup::Local,
            overview: include_str!("vault/overview.md").into(),
            surfaces: vec![
                "Searching and reading notes in a conversation".into(),
                "The notes you changed last, in each conversation".into(),
                "Changed notes and open checkboxes in Latest developments".into(),
            ],
            menu: Vec::new(),
            requires: Vec::new(),
            reach: vec![
                Reach::new("Reads", "The notes in the folder you choose, on this laptop."),
                Reach::new("Writes", "Only in its own folder inside it. Each write asks for an Approval."),
            ],
            crosses: false,
            applies: Applies::Live,
            icon: Some(Media {
                name: "icon.svg",
                content_type: "image/svg+xml",
                bytes: include_bytes!("vault/icon.svg"),
                caption: "",
            }),
            screenshots: Vec::new(),
        };
        Self { vault, harness, description }
    }

    fn changed(change: VaultChange) -> Outcome {
        match change {
            VaultChange::Changed(_) => Ok(()),
            VaultChange::Refused(VaultRefusal::NotAFolder) => {
                Err(Refusal::Invalid { key: PATH.into(), reason: "Not an existing folder.".into() })
            }
            VaultChange::Refused(VaultRefusal::WritableFolder(why)) => {
                Err(Refusal::Invalid { key: WRITABLE.into(), reason: why.into() })
            }
        }
    }
}

#[async_trait]
impl Feature for VaultFeature {
    fn description(&self) -> &FeatureDescription {
        &self.description
    }

    async fn detail(&self) -> Result<FeatureDetail, StoreError> {
        let view = self.vault.vault().await?;
        let harness = self.harness.settings_view().await;
        let on = harness.saved.get(SWITCH).as_deref() == Some("true");
        let stage = if view.path.is_some() { Stage::Ready } else { Stage::NotSetUp };
        let mut state = FeatureState::new(stage, on);
        if let Some(path) = &view.path {
            if view.available {
                state.status = Some(match view.source {
                    VaultSource::Configuration => format!("{path}, from the configuration."),
                    _ => path.clone(),
                });
            } else {
                state.problem =
                    Some(format!("The folder {path} does not exist, so the assistant does not read it."));
            }
        }
        let fields = vec![
            Field::new(PATH, "Folder", FieldKind::Path)
                .value(view.path.clone().unwrap_or_default())
                .note("The folder of your notes, such as an Obsidian vault."),
            Field::new(WRITABLE, "The assistant writes in", FieldKind::Text)
                .value(view.writable_folder.clone())
                .note("A folder inside the Vault. The assistant writes nowhere else."),
        ];
        let actions = vec![
            Action::new("forget", "Forget setup", ActionPlace::Remove)
                .enabled(view.source == VaultSource::Saved)
                .note("Forgets the folder you chose here. The configuration's folder applies again, if it names one.")
                .confirm("Forget the folder you chose for the Vault? Your notes stay where they are."),
        ];
        Ok(FeatureDetail { state, fields, actions })
    }

    async fn switch(&self, on: bool) -> Result<Outcome, StoreError> {
        Ok(match self.harness.save(&[(SWITCH.into(), on.to_string())]).await? {
            HarnessSave::Saved(_) => Ok(()),
            HarnessSave::Invalid(invalid) => {
                Err(Refusal::Invalid { key: invalid.key, reason: invalid.reason })
            }
        })
    }

    async fn save(&self, inputs: &[FieldInput]) -> Result<Outcome, StoreError> {
        let view = self.vault.vault().await?;
        let (mut path, mut writable) = (view.path.unwrap_or_default(), view.writable_folder);
        for input in inputs {
            let value = input.value.clone().unwrap_or_default().trim().to_string();
            match input.key.as_str() {
                PATH => path = value,
                WRITABLE => writable = value,
                other => return Ok(Err(Refusal::UnknownField(other.into()))),
            }
        }
        if inputs.is_empty() {
            return Ok(Ok(()));
        }
        if path.is_empty() {
            return Ok(Err(Refusal::Invalid {
                key: PATH.into(),
                reason: "Choose a folder, or turn the Vault off.".into(),
            }));
        }
        Ok(Self::changed(self.vault.choose(&path, Some(&writable)).await?))
    }

    async fn set_secret(&self, key: &str, _: &str) -> Result<Outcome, StoreError> {
        Ok(Err(Refusal::UnknownField(key.into())))
    }

    async fn remove_secret(&self, key: &str) -> Result<Outcome, StoreError> {
        Ok(Err(Refusal::UnknownField(key.into())))
    }

    async fn act(&self, action: &str, _: Option<&str>) -> Result<Outcome, StoreError> {
        match action {
            "forget" => {
                self.vault.forget().await?;
                Ok(Ok(()))
            }
            _ => Ok(Err(Refusal::UnknownAction)),
        }
    }
}
