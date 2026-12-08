use chrono::{DateTime, NaiveDate, Utc};
use pa_application::port::outbound::{MoneyStore, StoreError};
use pa_domain::model::MoneyAccountId;
use pa_domain::money::{
    AccountKind, AccountSource, BankSyncSettings, MoneyAccount, Transaction, TransactionFields,
};
use rusqlite::types::Type;
use rusqlite::{OptionalExtension, Row, params};

use super::SqliteStore;
use super::codec::{Id, decode_instant, encode_instant};

const ACCOUNT_COLUMNS: &str =
    "id, name, kind, currency, iban, bank, source, external_id, balance_cents, data_arrived";

const TRANSACTION_COLUMNS: &str = "account_id, key, booked, value_date, amount_cents, currency, counterparty_name, \
     counterparty_iban, description, kind, balance_after_cents, bank_reference";

fn unreadable(column: usize) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(column, Type::Text, "unknown value".into())
}

fn to_account(row: &Row<'_>) -> rusqlite::Result<MoneyAccount> {
    let kind: String = row.get(2)?;
    let source: String = row.get(6)?;
    Ok(MoneyAccount {
        id: MoneyAccountId(row.get::<_, Id>(0)?.0),
        name: row.get(1)?,
        kind: AccountKind::parse(&kind).ok_or_else(|| unreadable(2))?,
        currency: row.get(3)?,
        iban: row.get(4)?,
        bank: row.get(5)?,
        source: AccountSource::decode(&source).ok_or_else(|| unreadable(6))?,
        external_id: row.get(7)?,
        balance_cents: row.get(8)?,
        data_arrived: row.get::<_, Option<i64>>(9)?.map(decode_instant),
    })
}

fn day(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<NaiveDate>> {
    row.get::<_, Option<String>>(column)?
        .map(|text| text.parse::<NaiveDate>().map_err(|_| unreadable(column)))
        .transpose()
}

fn to_transaction(row: &Row<'_>) -> rusqlite::Result<Transaction> {
    Ok(Transaction {
        account: MoneyAccountId(row.get::<_, Id>(0)?.0),
        key: row.get(1)?,
        fields: TransactionFields {
            booked: day(row, 2)?.ok_or_else(|| unreadable(2))?,
            value_date: day(row, 3)?,
            amount_cents: row.get(4)?,
            currency: row.get(5)?,
            counterparty_name: row.get(6)?,
            counterparty_iban: row.get(7)?,
            description: row.get(8)?,
            kind: row.get(9)?,
            balance_after_cents: row.get(10)?,
            bank_reference: row.get(11)?,
        },
    })
}

impl MoneyStore for SqliteStore {
    fn add_account(&self, account: &MoneyAccount) -> Result<(), StoreError> {
        self.atomic(|c| {
            c.execute(
                "INSERT INTO money_accounts (id, name, kind, currency, iban, bank, source, external_id, balance_cents, \
                 data_arrived, position) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, \
                 (SELECT COALESCE(MAX(position) + 1, 0) FROM money_accounts))",
                params![
                    Id(account.id.0),
                    account.name,
                    account.kind.as_str(),
                    account.currency,
                    account.iban,
                    account.bank,
                    account.source.encode(),
                    account.external_id,
                    account.balance_cents,
                    account.data_arrived.map(encode_instant),
                ],
            )?;
            Ok(())
        })
    }

    fn accounts(&self) -> Result<Vec<MoneyAccount>, StoreError> {
        self.with(|c| {
            c.prepare(&format!("SELECT {ACCOUNT_COLUMNS} FROM money_accounts ORDER BY position"))?
                .query_map([], to_account)?
                .collect()
        })
    }

    fn account(&self, id: MoneyAccountId) -> Result<Option<MoneyAccount>, StoreError> {
        self.with(|c| {
            c.query_row(
                &format!("SELECT {ACCOUNT_COLUMNS} FROM money_accounts WHERE id = ?1"),
                [Id(id.0)],
                to_account,
            )
            .optional()
        })
    }

    fn add_transactions(
        &self,
        account: MoneyAccountId,
        transactions: &[Transaction],
        arrived: DateTime<Utc>,
    ) -> Result<usize, StoreError> {
        self.atomic(|c| {
            let added = insert(c, account, transactions)?;
            c.execute(
                "UPDATE money_accounts SET data_arrived = ?1 WHERE id = ?2",
                params![encode_instant(arrived), Id(account.0)],
            )?;
            Ok(added)
        })
    }

    fn sync_point(&self, account: MoneyAccountId) -> Result<Option<String>, StoreError> {
        self.with(|c| {
            c.query_row("SELECT sync_point FROM money_accounts WHERE id = ?1", [Id(account.0)], |row| {
                row.get(0)
            })
            .optional()
            .map(Option::flatten)
        })
    }

    fn add_synced(
        &self,
        account: MoneyAccountId,
        transactions: &[Transaction],
        point: Option<&str>,
        balance_cents: Option<i64>,
        arrived: DateTime<Utc>,
    ) -> Result<usize, StoreError> {
        self.atomic(|c| {
            let added = insert(c, account, transactions)?;
            c.execute(
                "UPDATE money_accounts SET sync_point = ?1, balance_cents = COALESCE(?2, balance_cents), \
                 data_arrived = ?3 WHERE id = ?4",
                params![point, balance_cents, encode_instant(arrived), Id(account.0)],
            )?;
            Ok(added)
        })
    }

    fn release_account(&self, account: MoneyAccountId) -> Result<bool, StoreError> {
        self.atomic(|c| {
            let changed = c.execute(
                "UPDATE money_accounts SET source = ?1, external_id = NULL, sync_point = NULL WHERE id = ?2",
                params![AccountSource::TransactionFiles.encode(), Id(account.0)],
            )?;
            Ok(changed > 0)
        })
    }

    fn bank_sync_settings(&self, extension: &str) -> Result<BankSyncSettings, StoreError> {
        self.with(|c| {
            c.query_row(
                "SELECT switched_on, confirmed, interval_minutes FROM money_extension_settings WHERE extension = ?1",
                [extension],
                |row| {
                    Ok(BankSyncSettings {
                        on: row.get(0)?,
                        confirmed: row.get(1)?,
                        interval_minutes: row.get(2)?,
                    })
                },
            )
            .optional()
            .map(Option::unwrap_or_default)
        })
    }

    fn save_bank_sync_settings(
        &self,
        extension: &str,
        settings: &BankSyncSettings,
    ) -> Result<(), StoreError> {
        self.atomic(|c| {
            c.execute(
                "INSERT INTO money_extension_settings (extension, switched_on, confirmed, interval_minutes) \
                 VALUES (?1, ?2, ?3, ?4) ON CONFLICT (extension) DO UPDATE SET switched_on = ?2, confirmed = ?3, \
                 interval_minutes = ?4",
                params![extension, settings.on, settings.confirmed, settings.interval_minutes],
            )?;
            Ok(())
        })
    }

    fn transactions(
        &self,
        account: MoneyAccountId,
        from: Option<NaiveDate>,
        to: Option<NaiveDate>,
    ) -> Result<Vec<Transaction>, StoreError> {
        self.with(|c| {
            c.prepare(&format!(
                "SELECT {TRANSACTION_COLUMNS} FROM money_transactions \
                 WHERE account_id = ?1 AND (?2 IS NULL OR booked >= ?2) AND (?3 IS NULL OR booked <= ?3) \
                 ORDER BY booked DESC, rowid DESC"
            ))?
            .query_map(
                params![Id(account.0), from.map(|d| d.to_string()), to.map(|d| d.to_string())],
                to_transaction,
            )?
            .collect()
        })
    }
}

/// Adds each Transaction whose key the account does not hold yet. How many were added.
fn insert(
    c: &rusqlite::Connection,
    account: MoneyAccountId,
    transactions: &[Transaction],
) -> rusqlite::Result<usize> {
    let mut insert = c.prepare(&format!(
        "INSERT OR IGNORE INTO money_transactions ({TRANSACTION_COLUMNS}) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)"
    ))?;
    let mut added = 0;
    for transaction in transactions {
        let f = &transaction.fields;
        added += insert.execute(params![
            Id(account.0),
            transaction.key,
            f.booked.to_string(),
            f.value_date.map(|d| d.to_string()),
            f.amount_cents,
            f.currency,
            f.counterparty_name,
            f.counterparty_iban,
            f.description,
            f.kind,
            f.balance_after_cents,
            f.bank_reference,
        ])?;
    }
    Ok(added)
}
