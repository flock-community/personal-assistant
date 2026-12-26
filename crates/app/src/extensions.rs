//! The task Extensions the backend ships (ADR 0046). `shipped` is the one place that lists them: a new task manager is a
//! crate of its own, one more entry there and a section in `ConnectorsConfig`. Nothing else in the backend names one.

use std::sync::Arc;

use pa_adapters::outbound::demo::DemoTasks;
use pa_application::feature::Media;
use pa_application::port::outbound::{
    BlockedCallLog, ExtensionDescription, ExtensionStorage, ExtensionStore, RegisteredExtension, TOKEN_KEY,
    TaskExtension,
};
use pa_extension_jira::JiraExtension;
use pa_extension_things::LiveThingsExtension;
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

/// Every shipped task Extension, with its configuration. The demo leaves Jira out: it reaches no account of the user.
pub fn shipped(config: &Config) -> Vec<Shipped> {
    let todoist = config.connectors.todoist.clone();
    let mut shipped = vec![
        Shipped {
            description: pa_extension_todoist::description(),
            settings: vec![("connectors.todoist.url", todoist.url.clone())],
            icon: Some(pa_extension_todoist::ICON),
            connect: Box::new(move |storage, blocked| {
                Ok(Arc::new(TodoistExtension::new(&todoist.url, storage, blocked)?))
            }),
        },
        Shipped {
            description: pa_extension_things::description(),
            settings: Vec::new(),
            icon: Some(pa_extension_things::ICON),
            connect: Box::new(|storage, _blocked| {
                Ok(Arc::new(LiveThingsExtension::live(storage)) as Arc<dyn TaskExtension>)
            }),
        },
    ];
    if !config.demo.enabled {
        shipped.push(Shipped {
            description: pa_extension_jira::description(),
            settings: Vec::new(),
            icon: Some(pa_extension_jira::ICON),
            connect: Box::new(|storage, blocked| Ok(Arc::new(JiraExtension::new(storage, blocked)))),
        });
    }
    shipped
}

/// The token a demo task manager is stored with, so the Features page offers to connect it (ADR 0073).
const DEMO_TOKEN: &str = "demo";

/// The shipped Extensions as the core takes them, each built once with the storage bound to its id. One without a token
/// stored is listed and answers that its credentials are refused. In demo mode `demo` takes the place of the Todoist
/// client, under Todoist's id, with a token stored when none is (ADR 0073).
pub fn registered(
    config: &Config,
    store: &Arc<dyn ExtensionStore>,
    blocked: &Arc<dyn BlockedCallLog>,
    demo: Option<DemoTasks>,
) -> anyhow::Result<Vec<RegisteredExtension>> {
    let demo: Option<Arc<dyn TaskExtension>> = demo.map(|tasks| Arc::new(tasks) as Arc<dyn TaskExtension>);
    let demo_id = pa_extension_todoist::description().id;
    shipped(config)
        .into_iter()
        .map(|extension| {
            let storage = ExtensionStorage::new(store.clone(), &extension.description.id);
            let client = match &demo {
                Some(demo) if extension.description.id == demo_id => {
                    if storage.get(TOKEN_KEY)?.is_none() {
                        storage.set(TOKEN_KEY, DEMO_TOKEN)?;
                    }
                    demo.clone()
                }
                _ => (extension.connect)(storage, blocked.clone()).map_err(anyhow::Error::msg)?,
            };
            Ok(RegisteredExtension { description: extension.description, client: Some(client) })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jira_is_always_shipped_and_the_demo_leaves_it_out() {
        let ships_jira = |config: &Config| shipped(config).iter().any(|e| e.description.id == "jira");
        let mut config = Config::default();
        assert!(ships_jira(&config));
        config.demo.enabled = true;
        assert!(!ships_jira(&config));
    }
}
