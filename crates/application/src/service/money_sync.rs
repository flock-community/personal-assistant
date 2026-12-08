//! The Sync of the Money accounts a Transactions Extension feeds (ADR 0078). One `MoneySync` serves one bank, and every
//! bank is served the same way: nothing here names one. It only reads: the contract has no write. It runs outside any
//! Session and outside a Round, and the model never starts it. The read is a fixed Lookup: it needs no further Approval
//! and writes no Disclosure.

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, Utc};
use pa_domain::model::MoneyAccountId;
use pa_domain::money::{AccountSource, BankSyncSettings, MoneyAccount, keyed};

use crate::port::outbound::{
    Clock, ExtensionDescription, ExtensionError, ExtensionStorage, MoneyExtension, MoneyStore,
    RemoteMoneyAccount, StoreError, TOKEN_KEY,
};

/// How far back the first read of a newly kept account goes.
pub const FIRST_READ_DAYS: i64 = 365;

#[derive(Debug, thiserror::Error)]
pub enum MoneySyncFailure {
    #[error("the extension failed: {0}")]
    Extension(ExtensionError),
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<ExtensionError> for MoneySyncFailure {
    fn from(error: ExtensionError) -> Self {
        Self::Extension(error)
    }
}

/// What a keep did with each account the user chose.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeepReport {
    /// The Money accounts made for the accounts that were not kept yet.
    pub kept: Vec<MoneyAccount>,
    /// Kept already.
    pub already: Vec<String>,
    /// Another Money account has the IBAN: one account has one source (ADR 0074).
    pub taken: Vec<String>,
    /// Closed or blocked at the Connector.
    pub inactive: Vec<String>,
    /// Not an account at the Connector.
    pub unknown: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MoneySyncReport {
    pub accounts: usize,
    pub added: usize,
}

/// How the last Sync went, for the Features page. Kept in memory: a start begins with none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastSync {
    pub at: DateTime<Utc>,
    pub outcome: Result<MoneySyncReport, String>,
}

pub struct MoneySync {
    store: Arc<dyn MoneyStore>,
    description: ExtensionDescription,
    extension: Arc<dyn MoneyExtension>,
    storage: ExtensionStorage,
    clock: Arc<dyn Clock>,
    last: Mutex<Option<LastSync>>,
    /// The accounts the Connector listed last, for the choice of accounts to keep.
    remote: Mutex<Option<Vec<RemoteMoneyAccount>>>,
    /// One Sync at a time.
    running: tokio::sync::Mutex<()>,
}

impl MoneySync {
    pub fn new(
        store: Arc<dyn MoneyStore>,
        description: ExtensionDescription,
        extension: Arc<dyn MoneyExtension>,
        storage: ExtensionStorage,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            store,
            description,
            extension,
            storage,
            clock,
            last: Mutex::new(None),
            remote: Mutex::new(None),
            running: tokio::sync::Mutex::new(()),
        }
    }

    pub fn description(&self) -> &ExtensionDescription {
        &self.description
    }

    fn source(&self) -> AccountSource {
        AccountSource::Extension(self.description.id.clone())
    }

    pub fn settings(&self) -> Result<BankSyncSettings, StoreError> {
        self.store.bank_sync_settings(&self.description.id)
    }

    pub fn save_settings(&self, settings: &BankSyncSettings) -> Result<(), StoreError> {
        self.store.save_bank_sync_settings(&self.description.id, settings)
    }

    /// Whether the key the Connector needs is stored.
    pub fn token_stored(&self) -> Result<bool, StoreError> {
        Ok(self.storage.get(TOKEN_KEY)?.is_some_and(|t| !t.trim().is_empty()))
    }

    /// Replaces the key the Connector needs, or removes it with what the Extension kept besides it.
    pub fn set_token(&self, token: Option<&str>) -> Result<(), StoreError> {
        match token {
            Some(token) => self.storage.set(TOKEN_KEY, token.trim()),
            None => {
                self.storage.remove(TOKEN_KEY)?;
                self.extension.forget()
            }
        }
    }

    pub fn last(&self) -> Option<LastSync> {
        self.last.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }

    /// The accounts the Connector listed last; None before the first listing since the start.
    pub fn listed(&self) -> Option<Vec<RemoteMoneyAccount>> {
        self.remote.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }

    /// The Money accounts this Extension feeds.
    pub fn kept(&self) -> Result<Vec<MoneyAccount>, StoreError> {
        Ok(self
            .store
            .accounts()?
            .into_iter()
            .filter(|a| a.source == self.source() && a.external_id.is_some())
            .collect())
    }

    /// The accounts at the Connector, for the user to choose the ones to keep. The answer is kept for `listed`.
    pub async fn remote_accounts(&self) -> Result<Vec<RemoteMoneyAccount>, ExtensionError> {
        let accounts = self.extension.accounts().await?;
        *self.remote.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(accounts.clone());
        Ok(accounts)
    }

    /// Keeps the accounts the user chose: each becomes a Money account whose source is this Extension. The next Sync
    /// reads its bookings of the last `FIRST_READ_DAYS` days.
    pub async fn keep(&self, ids: &[String]) -> Result<KeepReport, MoneySyncFailure> {
        let remote = self.remote_accounts().await?;
        let mut report = KeepReport::default();
        for id in ids {
            let held = self.store.accounts()?;
            let Some(account) = remote.iter().find(|a| &a.id == id) else {
                report.unknown.push(id.clone());
                continue;
            };
            if held.iter().any(|a| a.source == self.source() && a.external_id.as_ref() == Some(id)) {
                report.already.push(id.clone());
                continue;
            }
            if !account.active {
                report.inactive.push(id.clone());
                continue;
            }
            if account.iban.is_some() && held.iter().any(|a| a.iban == account.iban) {
                report.taken.push(id.clone());
                continue;
            }
            let kept = MoneyAccount {
                id: MoneyAccountId::mint(),
                name: account.name.clone(),
                kind: account.kind,
                currency: account.currency.clone(),
                iban: account.iban.clone(),
                bank: Some(self.description.name.clone()),
                source: self.source(),
                external_id: Some(id.clone()),
                balance_cents: account.balance_cents,
                data_arrived: None,
            };
            self.store.add_account(&kept)?;
            report.kept.push(kept);
        }
        Ok(report)
    }

    /// Stops keeping the accounts with these ids at the Connector. Their Transactions stay, and each account takes
    /// Transaction files from now on (ADR 0078). How many were released.
    pub fn release(&self, ids: &[String]) -> Result<usize, StoreError> {
        let mut released = 0;
        for account in self.kept()? {
            if account.external_id.as_ref().is_some_and(|id| ids.contains(id))
                && self.store.release_account(account.id)?
            {
                released += 1;
            }
        }
        Ok(released)
    }

    /// Runs a Sync when it is switched on, a key is stored and the interval has passed since the last one.
    pub async fn run_if_due(&self) {
        let Ok(settings) = self.settings() else { return };
        if !settings.on || !self.token_stored().unwrap_or(false) {
            return;
        }
        let due = match self.last() {
            None => true,
            Some(last) => {
                self.clock.now() - last.at >= Duration::minutes(i64::from(settings.interval_minutes))
            }
        };
        if due {
            let _recorded = self.run_and_record().await;
        }
    }

    /// Runs a Sync now and records how it went.
    pub async fn run_and_record(&self) -> Result<MoneySyncReport, String> {
        let outcome = self.run().await.map_err(|e| match e {
            MoneySyncFailure::Extension(error) if error.is_credentials_refused() => {
                format!("{} refused the key.", self.description.name)
            }
            MoneySyncFailure::Extension(error) if error.is_slow_down() => {
                format!("{} asked to slow down; the next Sync tries again.", self.description.name)
            }
            MoneySyncFailure::Extension(_) => format!("{} could not be read.", self.description.name),
            MoneySyncFailure::Store(_) => "The database failed.".into(),
        });
        match &outcome {
            Ok(report) => {
                tracing::info!(extension = %self.description.id, accounts = report.accounts, added = report.added, "money sync")
            }
            Err(_) => tracing::warn!(extension = %self.description.id, "money sync failed"),
        }
        *self.last.lock().unwrap_or_else(std::sync::PoisonError::into_inner) =
            Some(LastSync { at: self.clock.now(), outcome: outcome.clone() });
        outcome
    }

    /// Reads what is new for every kept account and adds it. Each account is stored all or none; an error stops the
    /// Sync, and the accounts read before it keep what they got.
    pub async fn run(&self) -> Result<MoneySyncReport, MoneySyncFailure> {
        let _one = self.running.lock().await;
        let kept = self.kept()?;
        if kept.is_empty() {
            return Ok(MoneySyncReport::default());
        }
        let remote = self.remote_accounts().await?;
        let from = (self.clock.now() - Duration::days(FIRST_READ_DAYS)).date_naive();
        let mut report = MoneySyncReport::default();
        for account in kept {
            let external = account.external_id.as_deref().unwrap_or_default();
            let since = self.store.sync_point(account.id)?;
            let read = self.extension.bookings(external, since.as_deref(), from).await?;
            let balance = remote.iter().find(|r| r.id == external).and_then(|r| r.balance_cents);
            let transactions = keyed(account.id, read.bookings);
            report.added += self.store.add_synced(
                account.id,
                &transactions,
                read.point.as_deref().or(since.as_deref()),
                balance,
                self.clock.now(),
            )?;
            report.accounts += 1;
        }
        Ok(report)
    }
}
