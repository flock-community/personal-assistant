use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use pa_application::feature::{Outcome, Refusal};
use pa_application::port::outbound::{
    AddedMailAccount, ApprovalStore, Connector, ExtensionStorage, MailAccountSetup, MailAccountUse,
    MailAssistStore, StoreError,
};
use pa_domain::mail::{account_of, is_mail_account};

use super::gmail_sign_in::is_address;
use super::mail_imap::{
    ImapMailConnector, MailAccountEntry, connector_name, mail_accounts, save_mail_accounts, try_login,
};

/// The key of the names of removed accounts, a JSON list. Old Approvals, Disclosures and mail ids still hold such a
/// name, so no later account gets it.
const REMOVED_NAMES: &str = "removed-names";
/// The key that is there while the user switched the accounts off.
const OFF: &str = "off";

/// The mail accounts the user added (ADR 0089): stored in the Feature's own storage, each with a Connector from the
/// start of the backend after it was added.
pub struct MailAccounts {
    program: String,
    /// A fake server on this machine, in the place of the server of every account.
    test_server: Option<String>,
    storage: ExtensionStorage,
    approvals: Arc<dyn ApprovalStore>,
    assist: Arc<dyn MailAssistStore>,
    running: Vec<Arc<ImapMailConnector>>,
    /// Held while what is stored changes, so no change is lost. Never held during a login.
    changing: Mutex<()>,
}

impl MailAccounts {
    /// With a Connector for each stored account. One that cannot be used is left out, so it does not stop the start.
    pub fn start(
        program: String,
        test_server: Option<String>,
        storage: ExtensionStorage,
        approvals: Arc<dyn ApprovalStore>,
        assist: Arc<dyn MailAssistStore>,
    ) -> Self {
        let stored = mail_accounts(&storage).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "the backend starts without the mail accounts");
            Vec::new()
        });
        let on = matches!(storage.get(OFF), Ok(None));
        let mut running: Vec<Arc<ImapMailConnector>> = Vec::new();
        for entry in stored {
            match ImapMailConnector::new(program.clone(), entry, test_server.as_deref()) {
                Some(account) if running.iter().all(|other| other.name() != account.name()) => {
                    account.turn(on);
                    running.push(Arc::new(account));
                }
                _ => tracing::warn!("a stored mail account has no usable name of its own and is left out"),
            }
        }
        Self { program, test_server, storage, approvals, assist, running, changing: Mutex::new(()) }
    }

    pub fn connectors(&self) -> impl Iterator<Item = Arc<dyn Connector>> {
        self.running.iter().map(|account| account.clone() as Arc<dyn Connector>)
    }

    fn change(&self) -> MutexGuard<'_, ()> {
        self.changing.lock().expect("the lock is not poisoned")
    }

    fn connector(&self, account: &str) -> Option<&Arc<ImapMailConnector>> {
        self.running.iter().find(|connector| connector.name() == connector_name(account))
    }

    fn removed_names(&self) -> Result<Vec<String>, StoreError> {
        let Some(text) = self.storage.get(REMOVED_NAMES)? else { return Ok(Vec::new()) };
        serde_json::from_str(&text)
            .map_err(|_| StoreError("the names of the removed mail accounts could not be read".into()))
    }

    fn name_refused(
        &self,
        name: &str,
        stored: &[MailAccountEntry],
    ) -> Result<Option<&'static str>, StoreError> {
        Ok(if !is_mail_account(&connector_name(name)) {
            Some("Use 1 to 12 lowercase letters or digits, such as work.")
        } else if stored.iter().any(|account| account.name == name) {
            Some("You already have a mail account with this name. Choose another one.")
        } else if self.removed_names()?.iter().any(|removed| removed == name) {
            Some("An account you removed had this name, and it is not used again. Choose another one.")
        } else {
            None
        })
    }

    /// Deletes the account with its password last, so whatever fails before leaves it on the page. What Mail assist made
    /// for its mail goes too: no later account gets the name, so nothing could open it again.
    fn delete(&self, name: &str, stored: &[MailAccountEntry]) -> Result<(), StoreError> {
        for standing in self.approvals.standing_always()? {
            if standing.connector == connector_name(name) {
                self.approvals.revoke_always(standing.id)?;
            }
        }
        let made = self.assist.all()?.into_iter().map(|entry| entry.mail_id);
        let failed = self.assist.failures()?.into_iter().map(|failure| failure.mail_id);
        for mail in made.chain(failed).filter(|mail| account_of(mail) == connector_name(name)) {
            self.assist.delete_for_mail(&mail)?;
        }
        let mut names = self.removed_names()?;
        if !names.iter().any(|removed| removed == name) {
            names.push(name.into());
            let text = serde_json::to_string(&names).expect("a list of names serialises");
            self.storage.set(REMOVED_NAMES, &text)?;
        }
        let kept: Vec<MailAccountEntry> =
            stored.iter().filter(|account| account.name != name).cloned().collect();
        save_mail_accounts(&self.storage, &kept)
    }
}

fn refused(key: &str, reason: &str) -> Outcome {
    Err(Refusal::Invalid { key: key.into(), reason: reason.into() })
}

#[async_trait]
impl MailAccountSetup for MailAccounts {
    fn on(&self) -> Result<bool, StoreError> {
        Ok(self.storage.get(OFF)?.is_none())
    }

    fn accounts(&self) -> Result<Vec<AddedMailAccount>, StoreError> {
        let on = self.on()?;
        let now = |name: &str| match self.connector(name) {
            None => MailAccountUse::AtNextStart,
            Some(connector) if on && !connector.enabled() => MailAccountUse::HalfRemoved,
            Some(_) => MailAccountUse::InUse,
        };
        Ok(mail_accounts(&self.storage)?
            .into_iter()
            .map(|MailAccountEntry { name, address, server, .. }| AddedMailAccount {
                now: now(&name),
                name,
                address,
                server,
            })
            .collect())
    }

    async fn switch(&self, on: bool) -> Result<(), StoreError> {
        {
            let _change = self.change();
            if on {
                let stored = mail_accounts(&self.storage)?;
                self.storage.remove(OFF)?;
                // A removed account keeps its Connector until the backend stops, and stays off.
                for connector in stored.iter().filter_map(|account| self.connector(&account.name)) {
                    connector.turn(true);
                }
            } else {
                self.running.iter().for_each(|connector| connector.turn(false));
                self.storage.set(OFF, "true")?;
            }
        }
        if !on {
            for connector in &self.running {
                connector.stop().await;
            }
        }
        Ok(())
    }

    async fn add(
        &self,
        name: &str,
        address: &str,
        server: &str,
        password: &str,
    ) -> Result<Outcome, StoreError> {
        let entry = MailAccountEntry {
            name: name.trim().into(),
            address: address.trim().into(),
            server: server.trim().into(),
            password: password.into(),
        };
        if let Some(why) = self.name_refused(&entry.name, &mail_accounts(&self.storage)?)? {
            return Ok(refused("name", why));
        }
        if !is_address(&entry.address) {
            return Ok(refused("address", "Enter the whole address, such as name@example.org."));
        }
        if entry.server.is_empty() || entry.server.contains(char::is_control) {
            return Ok(refused("server", "Enter the name of the server, such as imap.example.org."));
        }
        if entry.password.trim().is_empty() || entry.password.contains(char::is_control) {
            return Ok(refused("password", "Enter the password."));
        }
        if let Err(refusal) = try_login(&self.program, &entry, self.test_server.as_deref()).await {
            return Ok(Err(refusal));
        }
        let _change = self.change();
        // Read again: another account can have been added during the login.
        let mut stored = mail_accounts(&self.storage)?;
        if let Some(why) = self.name_refused(&entry.name, &stored)? {
            return Ok(refused("name", why));
        }
        stored.push(entry);
        save_mail_accounts(&self.storage, &stored)?;
        Ok(Ok(()))
    }

    async fn remove(&self, name: &str) -> Result<(), StoreError> {
        let connector = self.connector(name);
        let deleted = {
            let _change = self.change();
            let stored = mail_accounts(&self.storage)?;
            if stored.iter().all(|account| account.name != name) {
                return Ok(());
            }
            if let Some(connector) = connector {
                connector.turn(false);
            }
            self.delete(name, &stored)
        };
        if let Some(connector) = connector {
            if deleted.is_ok() {
                connector.forget();
            }
            connector.stop().await;
        }
        deleted
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use pa_application::port::outbound::ExtensionStore;
    use pa_application::testing::InMemoryStore;
    use pa_domain::connector::{ApprovalOrigin, StandingApproval};
    use pa_domain::model::ApprovalId;

    use super::*;

    /// A storage whose writes fail while `broken`.
    #[derive(Default)]
    struct Storage {
        kept: InMemoryStore,
        broken: AtomicBool,
    }

    impl ExtensionStore for Storage {
        fn get(&self, extension: &str, key: &str) -> Result<Option<String>, StoreError> {
            ExtensionStore::get(&self.kept, extension, key)
        }

        fn set(&self, extension: &str, key: &str, value: &str) -> Result<(), StoreError> {
            if self.broken.load(Ordering::SeqCst) {
                return Err(StoreError("the disk is full".into()));
            }
            ExtensionStore::set(&self.kept, extension, key, value)
        }

        fn remove(&self, extension: &str, key: &str) -> Result<(), StoreError> {
            ExtensionStore::remove(&self.kept, extension, key)
        }
    }

    /// The account "work", run by a program that takes every request and answers none.
    fn started() -> (Arc<Storage>, Arc<InMemoryStore>, Arc<MailAccounts>) {
        let (stored, approvals) = (Arc::new(Storage::default()), Arc::new(InMemoryStore::default()));
        let storage = ExtensionStorage::new(stored.clone(), super::super::MAIL_ACCOUNTS);
        let work = MailAccountEntry {
            name: "work".into(),
            address: "me@example.org".into(),
            server: "imap.example.org".into(),
            password: "hidden-word".into(),
        };
        save_mail_accounts(&storage, &[work]).unwrap();
        let accounts =
            MailAccounts::start("/bin/cat".into(), None, storage, approvals.clone(), approvals.clone());
        (stored, approvals, Arc::new(accounts))
    }

    #[tokio::test]
    async fn a_removal_that_fails_halfway_leaves_the_account_on_the_page_and_out_of_use() {
        let (stored, approvals, accounts) = started();
        approvals
            .grant(&StandingApproval {
                id: ApprovalId::mint(),
                connector: "mail-work".into(),
                tool: "search_messages".into(),
                session_id: None,
                origin: ApprovalOrigin::Model,
                granted_at: chrono::DateTime::UNIX_EPOCH,
            })
            .unwrap();
        stored.broken.store(true, Ordering::SeqCst);

        assert!(accounts.remove("work").await.is_err());

        let listed = accounts.accounts().unwrap();
        assert_eq!((listed.len(), listed[0].now), (1, MailAccountUse::HalfRemoved));
        assert!(accounts.connectors().all(|connector| !connector.enabled()));
        assert!(approvals.standing_always().unwrap().is_empty());

        stored.broken.store(false, Ordering::SeqCst);
        accounts.remove("work").await.unwrap();
        assert!(accounts.accounts().unwrap().is_empty());
        accounts.switch(true).await.unwrap();
        assert!(accounts.connectors().all(|connector| !connector.enabled()), "a removed account stays off");
    }

    #[tokio::test]
    async fn a_removal_ends_the_call_under_way_and_no_call_starts_the_program_again() {
        let (_, _, accounts) = started();
        let connector = accounts.connectors().next().unwrap();
        let calling = connector.clone();
        let call = tokio::spawn(async move { calling.call("search_messages", "{}").await });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!call.is_finished(), "the call waits for an answer");

        let ended = async {
            accounts.remove("work").await.unwrap();
            (call.await.unwrap(), connector.call("search_messages", "{}").await)
        };
        let (under_way, later) = tokio::time::timeout(Duration::from_secs(5), ended).await.unwrap();

        assert_eq!(under_way.unwrap_err().0, "The mail account is off");
        assert_eq!(later.unwrap_err().0, "The mail account is off");
        assert!(!accounts.running[0].runs().await);
    }

    #[tokio::test]
    async fn a_switch_that_is_off_is_off_after_a_start_too() {
        let (stored, approvals, accounts) = started();
        accounts.switch(false).await.unwrap();
        let storage = ExtensionStorage::new(stored, super::super::MAIL_ACCOUNTS);
        let accounts = MailAccounts::start("/bin/cat".into(), None, storage, approvals.clone(), approvals);
        assert!(accounts.connectors().all(|connector| !connector.enabled()));
        assert!(!accounts.on().unwrap());
        assert_eq!(accounts.accounts().unwrap()[0].now, MailAccountUse::InUse);
        accounts.switch(true).await.unwrap();
        assert!(accounts.connectors().all(|connector| connector.enabled()));
    }
}
