//! The task Extensions the backend ships (ADR 0046). `shipped` is the one place that lists them: a new task manager is a
//! crate of its own, one more entry there and a section in `ConnectorsConfig`. Nothing else in the backend names one.

use std::sync::Arc;

use pa_application::port::outbound::{
    BlockedCallLog, ExtensionDescription, RegisteredExtension, TaskExtension,
};
use pa_extension_todoist::TodoistExtension;

use crate::config::{Config, Environment};

/// Builds the client of an Extension from its token and the log that blocked calls are recorded in.
type Connect = Box<dyn Fn(&str, Arc<dyn BlockedCallLog>) -> Result<Arc<dyn TaskExtension>, String>>;

/// An Extension as the composition root knows it: how it describes itself, the settings of its configuration the client
/// may show, and how to build its client once a token is set.
pub struct Shipped {
    pub description: ExtensionDescription,
    /// Configuration key and value; never a secret.
    pub settings: Vec<(&'static str, String)>,
    connect: Connect,
}

/// Every shipped task Extension, with its configuration.
pub fn shipped(config: &Config) -> Vec<Shipped> {
    let todoist = config.connectors.todoist.clone();
    vec![Shipped {
        description: pa_extension_todoist::description(),
        settings: vec![("connectors.todoist.url", todoist.url.clone())],
        connect: Box::new(move |token, blocked| {
            Ok(Arc::new(TodoistExtension::new(&todoist.url, token, blocked)?))
        }),
    }]
}

impl Shipped {
    /// The token, when its environment variable is set and not blank.
    pub fn token(&self, environment: &dyn Environment) -> Option<String> {
        let token = environment.var(&self.description.token_variable)?;
        let token = token.trim();
        (!token.is_empty()).then(|| token.to_string())
    }
}

/// The shipped Extensions as the core takes them. One without a token is listed and has no client.
pub fn registered(
    config: &Config,
    environment: &dyn Environment,
    blocked: &Arc<dyn BlockedCallLog>,
) -> anyhow::Result<Vec<RegisteredExtension>> {
    shipped(config)
        .into_iter()
        .map(|extension| {
            let client = match extension.token(environment) {
                Some(token) => {
                    Some((extension.connect)(&token, blocked.clone()).map_err(anyhow::Error::msg)?)
                }
                None => None,
            };
            Ok(RegisteredExtension { description: extension.description, client })
        })
        .collect()
}
