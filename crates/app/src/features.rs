//! The Features the backend ships (ADR 0069). `registry` is the one place that lists them, in the order the Features
//! page shows them within a group. Every Feature ends up in a crate of its own; the built-in ones in `features/` still
//! live here and move one at a time, and `NOT_YET_IN_A_CRATE` names them so the debt stays visible.

pub(crate) mod ableton;
mod calendar;
mod gmail;
mod mail_accounts;
mod mail_assist;
mod mail_inbox_run;
mod rounds;
mod vault;
mod voice_notes;
mod web_search;

use std::sync::Arc;

use pa_adapters::outbound::ableton::AbletonLive;
use pa_application::feature::{Feature, FeatureRegistry, TaskSyncFeature};
use pa_application::port::outbound::{ConnectorSignIn, ExtensionStore, MailAccountSetup};
use pa_application::service::Services;
use pa_feature_mcp::McpServers;

use crate::config::{Config, Encryption};
use crate::extensions;

/// Whose storage holds the Gmail credentials the user entered.
pub const GMAIL: &str = gmail::ID;

/// The built-in Features whose code is still in the composition root. The test below keeps it true.
#[cfg(test)]
const NOT_YET_IN_A_CRATE: [&str; 10] = [
    gmail::ID,
    mail_accounts::ID,
    web_search::ID,
    calendar::ID,
    voice_notes::ID,
    vault::ID,
    mail_assist::ID,
    mail_inbox_run::ID,
    rounds::ID,
    ableton::ID,
];

/// Every Feature of the build: the built-in ones over the services, and one for each shipped task Extension.
/// `gmail_sign_in`
/// and `mail_accounts` are None in demo mode, which has a fixture mailbox.
pub fn registry(
    config: &Config,
    services: &Services,
    gmail_sign_in: Option<Arc<dyn ConnectorSignIn>>,
    mail_accounts: Option<Arc<dyn MailAccountSetup>>,
    mcp_servers: Arc<McpServers>,
    live: Arc<AbletonLive>,
    storage: Arc<dyn ExtensionStore>,
) -> FeatureRegistry {
    let harness = services.harness.clone();
    let encrypted = config.database.encryption != Encryption::Off;
    let without_gmail =
        mail_accounts.as_ref().and_then(|setup| setup.accounts().ok()).is_some_and(|added| !added.is_empty());
    let mut features: Vec<Arc<dyn Feature>> = vec![gmail::feature(harness.clone(), gmail_sign_in, encrypted)];
    if let Some(setup) = mail_accounts {
        features.push(Arc::new(mail_accounts::MailAccountsFeature::new(setup, encrypted)));
    }
    features.extend::<[Arc<dyn Feature>; 3]>([
        Arc::new(web_search::feature(harness.clone())),
        Arc::new(calendar::feature(harness.clone())),
        mcp_servers,
    ]);
    for shipped in extensions::shipped(config) {
        features.push(Arc::new(TaskSyncFeature::new(
            services.sync.clone(),
            &shipped.description,
            shipped.icon,
            Vec::new(),
        )));
    }
    features.extend::<[Arc<dyn Feature>; 6]>([
        Arc::new(voice_notes::VoiceNotesFeature::new(services.transcription.clone(), harness.clone())),
        Arc::new(vault::VaultFeature::new(services.vault.clone(), harness.clone())),
        Arc::new(ableton::AbletonFeature::new(live, storage)),
        Arc::new(mail_assist::feature(harness.clone(), without_gmail)),
        Arc::new(mail_inbox_run::MailInboxRunFeature::new(harness.clone(), services.mail_inbox_runs.clone())),
        Arc::new(rounds::RoundsFeature::new(harness, services.rounds.clone())),
    ]);
    FeatureRegistry::new(features)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_module_in_features_is_named_as_not_yet_in_a_crate() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/features");
        let mut modules: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|entry| {
                let name = entry.unwrap().file_name().to_string_lossy().to_string();
                name.strip_suffix(".rs").map(|stem| stem.replace('_', "-"))
            })
            .collect();
        modules.sort();
        let mut named: Vec<String> = NOT_YET_IN_A_CRATE.iter().map(ToString::to_string).collect();
        named.sort();
        assert_eq!(modules, named, "a built-in Feature moved to a crate, or a new one was added here");
    }
}
