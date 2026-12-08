//! The Sync of the Money accounts a Transactions Extension feeds (ADR 0078). It only reads: the contract has no write.
//! It runs outside any Session and outside a Round, and the model never starts it. The read is a fixed Lookup: it needs
//! no further Approval and writes no Disclosure.

use std::sync::Arc;

use chrono::Duration;
use pa_domain::model::MoneyAccountId;
use pa_domain::money::{AccountSource, MoneyAccount, keyed};

use crate::port::outbound::{
    Clock, ExtensionDescription, ExtensionError, MoneyExtension, MoneyStore, RemoteMoneyAccount, StoreError,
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

pub struct MoneySync {
    store: Arc<dyn MoneyStore>,
    description: ExtensionDescription,
    extension: Arc<dyn MoneyExtension>,
    clock: Arc<dyn Clock>,
}

impl MoneySync {
    pub fn new(
        store: Arc<dyn MoneyStore>,
        description: ExtensionDescription,
        extension: Arc<dyn MoneyExtension>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self { store, description, extension, clock }
    }

    fn source(&self) -> AccountSource {
        AccountSource::Extension(self.description.id.clone())
    }

    /// The accounts at the Connector, for the user to choose the ones to keep.
    pub async fn remote_accounts(&self) -> Result<Vec<RemoteMoneyAccount>, ExtensionError> {
        self.extension.accounts().await
    }

    /// Keeps the accounts the user chose: each becomes a Money account whose source is this Extension. The next Sync
    /// reads its bookings of the last `FIRST_READ_DAYS` days.
    pub async fn keep(&self, ids: &[String]) -> Result<KeepReport, MoneySyncFailure> {
        let remote = self.extension.accounts().await?;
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

    /// Reads what is new for every kept account and adds it. Each account is stored all or none; an error stops the
    /// Sync, and the accounts read before it keep what they got.
    pub async fn run(&self) -> Result<MoneySyncReport, MoneySyncFailure> {
        let kept: Vec<MoneyAccount> = self
            .store
            .accounts()?
            .into_iter()
            .filter(|a| a.source == self.source() && a.external_id.is_some())
            .collect();
        if kept.is_empty() {
            return Ok(MoneySyncReport::default());
        }
        let remote = self.extension.accounts().await?;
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
