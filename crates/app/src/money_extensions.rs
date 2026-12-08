//! The Transactions Extensions the backend ships (ADR 0078): the banks a Sync can read. `shipped` is the one place that
//! lists them. A new bank is a crate of its own that implements `MoneyExtension`, one more entry here and a section in
//! `ConnectorsConfig`; its Feature, its Sync and its settings come with that. Nothing else in the backend names one.

use std::sync::Arc;

use pa_application::feature::Media;
use pa_application::port::outbound::{
    BlockedCallLog, Clock, ExtensionDescription, ExtensionStorage, ExtensionStore, MoneyExtension, MoneyStore,
};
use pa_application::service::MoneySync;
use pa_extension_bunq::BunqExtension;

use crate::config::Config;

/// Builds the client of a bank from its storage and the log that blocked calls are recorded in.
type Connect =
    Box<dyn Fn(ExtensionStorage, Arc<dyn BlockedCallLog>) -> Result<Arc<dyn MoneyExtension>, String>>;

/// A bank as the composition root knows it.
pub struct Shipped {
    pub description: ExtensionDescription,
    /// Its icon on the Features page (ADR 0069).
    pub icon: Option<Media>,
    connect: Connect,
}

/// Every shipped bank, with its configuration.
pub fn shipped(config: &Config) -> Vec<Shipped> {
    let bunq = config.connectors.bunq.clone();
    vec![Shipped {
        description: pa_extension_bunq::description(),
        icon: None,
        connect: Box::new(move |storage, blocked| Ok(Arc::new(BunqExtension::new(&bunq, storage, blocked)?))),
    }]
}

/// A bank with its Sync, built once with the storage bound to its id.
pub struct Bank {
    pub sync: Arc<MoneySync>,
    pub icon: Option<Media>,
}

/// The Sync of every shipped bank. A bank without a key stored is listed and reads nothing.
pub fn syncs(
    config: &Config,
    money: &Arc<dyn MoneyStore>,
    storage: &Arc<dyn ExtensionStore>,
    blocked: &Arc<dyn BlockedCallLog>,
    clock: &Arc<dyn Clock>,
) -> anyhow::Result<Vec<Bank>> {
    shipped(config)
        .into_iter()
        .map(|bank| {
            let storage = ExtensionStorage::new(storage.clone(), &bank.description.id);
            let client = (bank.connect)(storage.clone(), blocked.clone()).map_err(anyhow::Error::msg)?;
            let sync = MoneySync::new(money.clone(), bank.description, client, storage, clock.clone());
            Ok(Bank { sync: Arc::new(sync), icon: bank.icon })
        })
        .collect()
}
