use std::sync::{Arc, Mutex, OnceLock};

use async_trait::async_trait;

use crate::harness::Harness;
use crate::port::inbound::{HarnessSave, HarnessSettings, HarnessView, SecretStatus};
use crate::port::outbound::{Connector, HarnessStore, StoreError};
use crate::settings::LiveSettings;

type ThinkingHook = Arc<dyn Fn(bool) + Send + Sync>;

/// What the backend started with (ADR 0036): the configuration, what the user had saved over it, and what runs.
/// `running` differs from `saved` where a saved value could not apply, such as a Connector without its credentials.
#[derive(Clone, Debug)]
pub struct HarnessStart {
    pub defaults: Harness,
    pub saved: Harness,
    pub running: Harness,
    pub fixed: Vec<(&'static str, Option<String>)>,
    pub secrets: Vec<SecretStatus>,
}

impl HarnessStart {
    /// The configuration as is, with nothing saved over it.
    pub fn of(harness: Harness) -> Self {
        Self {
            defaults: harness.clone(),
            saved: harness.clone(),
            running: harness,
            fixed: Vec::new(),
            secrets: Vec::new(),
        }
    }
}

/// Saves the user's Harness Settings over the configuration and applies the live ones at once (ADR 0036).
pub struct HarnessService {
    start: HarnessStart,
    saved: Mutex<Harness>,
    live: LiveSettings,
    store: Arc<dyn HarnessStore>,
    connectors: Vec<Arc<dyn Connector>>,
    thinking: OnceLock<ThinkingHook>,
}

impl HarnessService {
    pub fn new(
        start: HarnessStart,
        live: LiveSettings,
        store: Arc<dyn HarnessStore>,
        connectors: Vec<Arc<dyn Connector>>,
    ) -> Self {
        let saved = Mutex::new(start.saved.clone());
        Self { start, saved, live, store, connectors, thinking: OnceLock::new() }
    }

    /// Called with `inference.enable_thinking` on each save: the model adapter holds it, not a service.
    pub fn on_thinking_changed(&self, hook: ThinkingHook) {
        let _ = self.thinking.set(hook);
    }

    fn view_of(&self, saved: &Harness) -> HarnessView {
        HarnessView {
            saved: saved.clone(),
            defaults: self.start.defaults.clone(),
            overridden: saved.differing(&self.start.defaults),
            restart_pending: saved.live_over(&self.start.running).differing(saved),
            fixed: self.start.fixed.clone(),
            secrets: self.start.secrets.clone(),
            unreachable: Vec::new(),
        }
    }

    /// The view with each running Connector asked whether its service answers, such as SearXNG for web search.
    async fn probed(&self, mut view: HarnessView) -> HarnessView {
        for connector in self.connectors.iter().filter(|c| c.enabled()) {
            view.unreachable.extend(connector.unreachable().await);
        }
        view
    }

    fn apply(&self, saved: &mut Harness, next: Harness) -> Result<HarnessView, StoreError> {
        self.store.replace_overrides(&next.overrides_over(&self.start.defaults))?;
        let live = next.live_over(&self.start.running);
        self.live.set(live.settings.clone());
        if let Some(hook) = self.thinking.get() {
            hook(live.enable_thinking);
        }
        let changed = saved.differing(&next);
        *saved = next;
        tracing::info!(changed = ?changed, "Harness Settings saved");
        Ok(self.view_of(saved))
    }
}

#[async_trait]
impl HarnessSettings for HarnessService {
    async fn view(&self) -> HarnessView {
        let view = self.view_of(&self.saved.lock().expect("harness lock"));
        self.probed(view).await
    }

    async fn settings_view(&self) -> HarnessView {
        self.view_of(&self.saved.lock().expect("harness lock"))
    }

    async fn save(&self, values: &[(String, String)]) -> Result<HarnessSave, StoreError> {
        let saved = {
            let mut saved = self.saved.lock().expect("harness lock");
            let mut next = saved.clone();
            for (key, value) in values {
                if let Err(invalid) = next.set(key, value) {
                    return Ok(HarnessSave::Invalid(invalid));
                }
            }
            match next.validated() {
                Ok(next) => self.apply(&mut saved, next)?,
                Err(invalid) => return Ok(HarnessSave::Invalid(invalid)),
            }
        };
        Ok(HarnessSave::Saved(Box::new(self.probed(saved).await)))
    }

    async fn reset(&self) -> Result<HarnessView, StoreError> {
        let view = {
            let mut saved = self.saved.lock().expect("harness lock");
            let defaults = self.start.defaults.clone();
            self.apply(&mut saved, defaults)?
        };
        Ok(self.probed(view).await)
    }
}
