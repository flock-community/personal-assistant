use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use pa_domain::context::{ONBOARDING_STANCE, TokenCounter, system_framing};
use pa_domain::model::{Session, SessionId};
use pa_domain::modes::{InvalidMode, ModeCatalog, ModeDefinition};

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

    pub fn save_catalog(&self, catalog: ModeCatalog) -> Result<Result<ModeCatalog, InvalidMode>, StoreError> {
        let catalog = catalog.trimmed();
        if let Err(invalid) = catalog.validate(&self.current()?) {
            return Ok(Err(invalid));
        }
        let ordinary = Session::new(SessionId(String::new()), Utc::now(), None);
        for (index, mode) in catalog.modes.iter().enumerate() {
            if !self.fits(&ordinary, &mode.prompt)? {
                return Ok(Err(InvalidMode { field: format!("modes[{index}].prompt") }));
            }
        }
        self.store.save_mode_catalog(&catalog)?;
        tracing::info!(modes = catalog.modes.len(), "modes saved");
        Ok(Ok(catalog))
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

    async fn save(&self, catalog: ModeCatalog) -> Result<Result<ModeCatalog, InvalidMode>, StoreError> {
        self.save_catalog(catalog)
    }
}
