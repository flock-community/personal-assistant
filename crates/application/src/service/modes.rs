use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use pa_domain::context::{ONBOARDING_STANCE, TokenCounter, stance_reminder, system_framing};
use pa_domain::model::{Session, SessionId};
use pa_domain::modes::{InvalidMode, MAX_PROMPT_CHARS, ModeCatalog, ModeDefinition};

use crate::port::inbound::Modes;
use crate::port::outbound::{ModeStore, StoreError};
use crate::service::AssistantService;
use crate::settings::LiveSettings;

/// The Modes the user manages (ADR 0043): the stored catalog, else the built-in one.
pub struct ModeService {
    store: Arc<dyn ModeStore>,
    assistant: Arc<AssistantService>,
    settings: LiveSettings,
    tokens: Arc<dyn TokenCounter>,
}

impl ModeService {
    pub fn new(
        store: Arc<dyn ModeStore>,
        assistant: Arc<AssistantService>,
        settings: LiveSettings,
        tokens: Arc<dyn TokenCounter>,
    ) -> Self {
        Self { store, assistant, settings, tokens }
    }

    pub fn current(&self) -> Result<ModeCatalog, StoreError> {
        Ok(self.store.mode_catalog()?.map_or_else(ModeCatalog::default, ModeCatalog::with_built_ins))
    }

    /// The Stance the System Framing holds for `mode`. A Stance that no longer fits under the framing cap, after the
    /// assistant was renamed or the place changed, gives way to the Sparring one, so the reply never fails on it.
    pub fn stance(&self, session: &Session, mode: &ModeDefinition) -> Result<String, StoreError> {
        Ok(if self.fits(session, &mode.prompt)? {
            mode.prompt.clone()
        } else {
            ONBOARDING_STANCE.to_string()
        })
    }

    /// The Stance of `mode` once more, for the end of the last current Message, when the user wrote it (ADR 0090). The
    /// Stances the assistant comes with stay in the framing only, as their evaluation ran. None in Onboarding.
    pub fn reminder(&self, session: &Session, mode: &ModeDefinition) -> Result<Option<String>, StoreError> {
        let as_shipped =
            mode.built_in().is_some_and(|built_in| built_in.default_prompt().trim() == mode.prompt.trim());
        if session.is_onboarding() || as_shipped || !self.fits(session, &mode.prompt)? {
            return Ok(None);
        }
        Ok(Some(stance_reminder(&mode.prompt, &self.assistant.current()?, &self.settings.get().place)))
    }

    pub fn save_catalog(&self, catalog: ModeCatalog) -> Result<Result<ModeCatalog, InvalidMode>, StoreError> {
        let catalog = catalog.trimmed();
        if let Err(invalid) = catalog.validate(&self.current()?) {
            return Ok(Err(invalid));
        }
        let ordinary = ordinary_session();
        for (index, mode) in catalog.modes.iter().enumerate() {
            if !mode.retired && !self.fits(&ordinary, &mode.prompt)? {
                return Ok(Err(InvalidMode { field: format!("modes[{index}].prompt") }));
            }
        }
        self.store.save_mode_catalog(&catalog)?;
        tracing::info!(modes = catalog.modes.len(), "modes saved");
        Ok(Ok(catalog))
    }

    fn longest_prompt(&self) -> Result<usize, StoreError> {
        let ordinary = ordinary_session();
        let (mut longest, mut over) = (0, MAX_PROMPT_CHARS + 1);
        while over - longest > 1 {
            let length = (longest + over) / 2;
            if self.fits(&ordinary, &"x".repeat(length))? {
                longest = length;
            } else {
                over = length;
            }
        }
        Ok(longest)
    }

    fn fits(&self, session: &Session, prompt: &str) -> Result<bool, StoreError> {
        let settings = self.settings.get();
        let framing =
            system_framing(session, &self.assistant.current()?, &settings.place, settings.onboarding, prompt);
        Ok(self.tokens.count(&framing) <= settings.budget.framing)
    }
}

#[async_trait]
impl Modes for ModeService {
    async fn catalog(&self) -> Result<ModeCatalog, StoreError> {
        self.current()
    }

    async fn prompt_limit(&self) -> Result<usize, StoreError> {
        self.longest_prompt()
    }

    async fn save(&self, catalog: ModeCatalog) -> Result<Result<ModeCatalog, InvalidMode>, StoreError> {
        self.save_catalog(catalog)
    }
}

fn ordinary_session() -> Session {
    Session::new(SessionId(String::new()), Utc::now(), None)
}
