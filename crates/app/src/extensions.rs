//! The task Extensions the backend ships (ADR 0046). `shipped` is the one place that lists them: a new task manager is a
//! crate of its own, one more entry there and a section in `ConnectorsConfig`. Nothing else in the backend names one.

use std::sync::Arc;

use pa_application::feature::Media;
use pa_application::port::outbound::{
    BlockedCallLog, ExtensionDescription, ExtensionStorage, ExtensionStore, RegisteredExtension,
    TaskExtension,
};
use pa_extension_todoist::TodoistExtension;

use crate::config::Config;

/// Builds the client of an Extension from its storage and the log that blocked calls are recorded in.
type Connect =
    Box<dyn Fn(ExtensionStorage, Arc<dyn BlockedCallLog>) -> Result<Arc<dyn TaskExtension>, String>>;

/// An Extension as the composition root knows it: how it describes itself, the settings of its configuration the client
/// may show, and how to build its client.
pub struct Shipped {
    pub description: ExtensionDescription,
    /// Configuration key and value; never a secret.
    pub settings: Vec<(&'static str, String)>,
    /// Its icon on the Features page (ADR 0069).
    pub icon: Option<Media>,
    connect: Connect,
}

/// Every shipped task Extension, with its configuration.
pub fn shipped(config: &Config) -> Vec<Shipped> {
    let todoist = config.connectors.todoist.clone();
    vec![Shipped {
        description: pa_extension_todoist::description(),
        settings: vec![("connectors.todoist.url", todoist.url.clone())],
        icon: Some(pa_extension_todoist::ICON),
        connect: Box::new(move |storage, blocked| {
            Ok(Arc::new(TodoistExtension::new(&todoist.url, storage, blocked)?))
        }),
    }]
}

/// The shipped Extensions as the core takes them, each built once with the storage bound to its id. One without a token
/// stored is listed and answers that its credentials are refused.
pub fn registered(
    config: &Config,
    store: &Arc<dyn ExtensionStore>,
    blocked: &Arc<dyn BlockedCallLog>,
) -> anyhow::Result<Vec<RegisteredExtension>> {
    shipped(config)
        .into_iter()
        .map(|extension| {
            let storage = ExtensionStorage::new(store.clone(), &extension.description.id);
            let client = (extension.connect)(storage, blocked.clone()).map_err(anyhow::Error::msg)?;
            Ok(RegisteredExtension { description: extension.description, client: Some(client) })
        })
        .collect()
}
