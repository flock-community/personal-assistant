//! The user's Money accounts, and the Transaction files that bring their Transactions in (ADR 0074).

use std::sync::Arc;

use chrono::NaiveDate;
use pa_domain::model::MoneyAccountId;
use pa_domain::money::{
    AccountKind, AccountSource, MoneyAccount, Transaction, currency_code, keyed, normalize_iban,
};

use crate::port::outbound::{
    Clock, FileRefusal, MoneyStore, StoreError, TransactionFileFormat, TransactionFileReader,
};

/// What the user gives to add a Money account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountDraft {
    pub name: String,
    pub kind: AccountKind,
    pub currency: String,
    pub iban: Option<String>,
    pub bank: Option<String>,
    pub source: AccountSource,
}

/// Why a Money account was not added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountRefusal {
    BlankName,
    /// Not three letters.
    Currency,
    /// Another account has the IBAN.
    IbanTaken,
}

/// What an import of a Transaction file did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportOutcome {
    Imported(ImportReport),
    UnknownAccount,
    /// The account's Account source is not Transaction files: a file would give a second copy of what its source
    /// brings.
    NotFromFiles,
    /// The file names an account with another IBAN.
    OtherAccount,
    /// A booking in the file is in another currency than the account.
    OtherCurrency,
    Refused(FileRefusal),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportReport {
    pub format: TransactionFileFormat,
    pub added: usize,
    /// Bookings whose Transaction key the account held already.
    pub kept: usize,
    pub first: Option<NaiveDate>,
    pub last: Option<NaiveDate>,
}

pub struct MoneyService {
    store: Arc<dyn MoneyStore>,
    reader: Arc<dyn TransactionFileReader>,
    clock: Arc<dyn Clock>,
}

impl MoneyService {
    pub fn new(
        store: Arc<dyn MoneyStore>,
        reader: Arc<dyn TransactionFileReader>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self { store, reader, clock }
    }

    pub async fn add_account(
        &self,
        draft: AccountDraft,
    ) -> Result<Result<MoneyAccount, AccountRefusal>, StoreError> {
        let name = draft.name.trim();
        if name.is_empty() {
            return Ok(Err(AccountRefusal::BlankName));
        }
        let Some(currency) = currency_code(&draft.currency) else {
            return Ok(Err(AccountRefusal::Currency));
        };
        let iban = draft.iban.as_deref().map(normalize_iban).filter(|iban| !iban.is_empty());
        if let Some(iban) = &iban
            && self.store.accounts()?.iter().any(|a| a.iban.as_ref() == Some(iban))
        {
            return Ok(Err(AccountRefusal::IbanTaken));
        }
        let account = MoneyAccount {
            id: MoneyAccountId::mint(),
            name: name.into(),
            kind: draft.kind,
            currency,
            iban,
            bank: draft.bank.map(|b| b.trim().to_string()).filter(|b| !b.is_empty()),
            source: draft.source,
            external_id: None,
            balance_cents: None,
            data_arrived: None,
        };
        self.store.add_account(&account)?;
        Ok(Ok(account))
    }

    pub async fn accounts(&self) -> Result<Vec<MoneyAccount>, StoreError> {
        self.store.accounts()
    }

    /// Reads the file and adds each booking whose Transaction key the account does not hold, all or none. The file is
    /// not kept.
    pub async fn import_file(
        &self,
        account: MoneyAccountId,
        bytes: &[u8],
    ) -> Result<ImportOutcome, StoreError> {
        let Some(account) = self.store.account(account)? else {
            return Ok(ImportOutcome::UnknownAccount);
        };
        if account.source != AccountSource::TransactionFiles {
            return Ok(ImportOutcome::NotFromFiles);
        }
        let mut file = match self.reader.read(bytes) {
            Ok(file) => file,
            Err(refusal) => return Ok(ImportOutcome::Refused(refusal)),
        };
        if let (Some(theirs), Some(ours)) = (&file.iban, &account.iban)
            && theirs != ours
        {
            return Ok(ImportOutcome::OtherAccount);
        }
        // A file that names no currency means the account's.
        for booking in file.bookings.iter_mut().filter(|b| b.currency.is_empty()) {
            booking.currency.clone_from(&account.currency);
        }
        if file.bookings.iter().any(|b| !b.currency.eq_ignore_ascii_case(&account.currency)) {
            return Ok(ImportOutcome::OtherCurrency);
        }
        let first = file.bookings.iter().map(|b| b.booked).min();
        let last = file.bookings.iter().map(|b| b.booked).max();
        let transactions: Vec<Transaction> = keyed(account.id, file.bookings);
        let added = self.store.add_transactions(account.id, &transactions, self.clock.now())?;
        Ok(ImportOutcome::Imported(ImportReport {
            format: file.format,
            added,
            kept: transactions.len() - added,
            first,
            last,
        }))
    }

    /// The account's Transactions booked from `from` to `to`, newest first. None for an unknown account.
    pub async fn transactions(
        &self,
        account: MoneyAccountId,
        from: Option<NaiveDate>,
        to: Option<NaiveDate>,
    ) -> Result<Option<Vec<Transaction>>, StoreError> {
        if self.store.account(account)?.is_none() {
            return Ok(None);
        }
        self.store.transactions(account, from, to).map(Some)
    }
}
