//! Money accounts and Transaction files (ADR 0074): the CAMT.053 and bunq CSV readers, and an import into a real
//! database that adds each booking once. The fixtures are made up and hold no real account.

use std::sync::Arc;

use chrono::NaiveDate;
use pa_adapters::outbound::persistence::SqliteStore;
use pa_adapters::outbound::transaction_files::TransactionFiles;
use pa_application::port::outbound::{FileRefusal, MoneyStore, TransactionFileFormat, TransactionFileReader};
use pa_application::service::{AccountDraft, AccountRefusal, ImportOutcome, MoneyService};
use pa_application::testing::SteppingClock;
use pa_domain::model::MoneyAccountId;
use pa_domain::money::{AccountKind, AccountSource, MoneyAccount};

const CAMT: &[u8] = include_bytes!("fixtures/money/camt053.xml");
const BUNQ: &[u8] = include_bytes!("fixtures/money/bunq.csv");

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn service() -> (MoneyService, SqliteStore) {
    let store = SqliteStore::open_in_memory().unwrap();
    let clock = Arc::new(SteppingClock::starting_at("2026-12-01T08:00:00Z".parse().unwrap()));
    (MoneyService::new(Arc::new(store.clone()), Arc::new(TransactionFiles), clock), store)
}

fn draft(iban: Option<&str>, source: AccountSource) -> AccountDraft {
    AccountDraft {
        name: "Daily".into(),
        kind: AccountKind::Checking,
        currency: "eur".into(),
        iban: iban.map(String::from),
        bank: Some("bunq".into()),
        source,
    }
}

async fn account(service: &MoneyService, iban: Option<&str>) -> MoneyAccount {
    service.add_account(draft(iban, AccountSource::TransactionFiles)).await.unwrap().unwrap()
}

#[test]
fn a_camt053_file_gives_signed_amounts_counterparties_and_references() {
    let file = TransactionFiles.read(CAMT).unwrap();

    assert_eq!(file.format, TransactionFileFormat::Camt053);
    assert_eq!(file.iban.as_deref(), Some("NL02TEST0123456789"));
    let [salary, groceries, coffee] = file.bookings.as_slice() else { panic!("three entries") };
    assert_eq!(salary.amount_cents, 250_000);
    assert_eq!(
        salary.counterparty_name.as_deref(),
        Some("Example Employer B.V."),
        "money in names the debtor"
    );
    assert_eq!(salary.counterparty_iban.as_deref(), Some("NL91TEST0417164300"));
    assert_eq!(salary.bank_reference.as_deref(), Some("REF-0001"));
    assert_eq!(salary.value_date, Some(day("2026-11-25")));
    assert_eq!(groceries.amount_cents, -4210);
    assert_eq!(groceries.booked, day("2026-11-26"), "a date with a time keeps its day");
    assert_eq!(
        groceries.counterparty_name.as_deref(),
        Some("Groceries & More"),
        "money out names the creditor"
    );
    assert_eq!(groceries.description, "Order 1234 week 48");
    assert_eq!(
        groceries.bank_reference.as_deref(),
        Some("ENTRY-2"),
        "the entry reference when there is no other"
    );
    assert_eq!(groceries.kind.as_deref(), Some("iDEAL"));
    assert_eq!(coffee.description, "Coffee corner", "the additional information when there is no remittance");
    assert_eq!(coffee.bank_reference, None);
    assert!(file.bookings.iter().all(|b| b.currency == "EUR"));
}

#[test]
fn a_bunq_csv_reads_comma_decimals_and_quoted_delimiters() {
    let file = TransactionFiles.read(BUNQ).unwrap();

    assert_eq!(file.format, TransactionFileFormat::Csv("bunq"));
    assert_eq!(file.iban.as_deref(), Some("NL02TEST0123456789"));
    assert_eq!(file.bookings.len(), 4);
    assert_eq!(file.bookings[0].amount_cents, 250_000);
    assert_eq!(file.bookings[1].amount_cents, -4210);
    assert_eq!(file.bookings[1].counterparty_name.as_deref(), Some("Groceries; and More"));
    assert_eq!(file.bookings[2].counterparty_iban, None, "an empty cell is no IBAN");
    assert!(file.bookings.iter().all(|b| b.currency.is_empty()), "the export names no currency");
}

#[test]
fn a_file_of_no_known_format_is_refused() {
    assert_eq!(TransactionFiles.read(b"hello,world\n1,2\n").unwrap_err(), FileRefusal::UnknownFormat);
    assert_eq!(TransactionFiles.read(b"<html><body/></html>").unwrap_err(), FileRefusal::UnknownFormat);
    assert_eq!(TransactionFiles.read(b"").unwrap_err(), FileRefusal::UnknownFormat);
}

#[test]
fn a_bad_row_is_refused_by_its_line_and_column_and_never_its_value() {
    let csv = "\"Date\";\"Interest Date\";\"Amount\";\"Account\";\"Counterparty\";\"Name\";\"Description\"\n\
               \"2026-11-25\";\"\";\"lots of money\";\"\";\"\";\"Secret Name\";\"x\"\n";
    let FileRefusal::Malformed(reason) = TransactionFiles.read(csv.as_bytes()).unwrap_err() else {
        panic!("malformed")
    };
    assert_eq!(reason, "line 2: column `amount` is missing or not valid");
    assert!(!reason.contains("lots") && !reason.contains("Secret"));
}

#[test]
fn a_file_with_two_accounts_is_refused() {
    let csv = "\"Date\";\"Interest Date\";\"Amount\";\"Account\";\"Counterparty\";\"Name\";\"Description\"\n\
               \"2026-11-25\";\"\";\"-1,00\";\"NL02TEST0123456789\";\"\";\"\";\"a\"\n\
               \"2026-11-25\";\"\";\"-1,00\";\"NL03TEST0123456789\";\"\";\"\";\"b\"\n";
    assert_eq!(TransactionFiles.read(csv.as_bytes()).unwrap_err(), FileRefusal::SeveralAccounts);
}

#[tokio::test]
async fn a_second_import_of_the_same_file_adds_nothing_and_two_equal_payments_stay_two() {
    let (service, _) = service();
    let daily = account(&service, Some("NL02 TEST 0123 4567 89")).await;

    let ImportOutcome::Imported(first) = service.import_file(daily.id, BUNQ).await.unwrap() else { panic!() };
    let ImportOutcome::Imported(again) = service.import_file(daily.id, BUNQ).await.unwrap() else { panic!() };

    assert_eq!((first.added, first.kept), (4, 0), "the two coffees of one day are two Transactions");
    assert_eq!((again.added, again.kept), (0, 4));
    assert_eq!((first.first, first.last), (Some(day("2026-11-25")), Some(day("2026-11-27"))));
    let kept = service.transactions(daily.id, None, None).await.unwrap().unwrap();
    assert_eq!(kept.len(), 4);
    assert_eq!(kept[0].fields.booked, day("2026-11-27"), "newest first");
    assert!(
        kept.iter().all(|t| t.fields.currency == "EUR"),
        "the account's currency where the file names none"
    );
}

#[tokio::test]
async fn an_overlapping_camt_file_adds_only_the_new_entries() {
    let (service, store) = service();
    let daily = account(&service, None).await;
    let first_two = String::from_utf8(CAMT.to_vec()).unwrap();
    // The same statement without its last entry, as an export of an earlier day would be.
    let cut = first_two.rfind("<Ntry>").unwrap();
    let end = first_two.rfind("</Stmt>").unwrap();
    let earlier = format!("{}{}", &first_two[..cut], &first_two[end..]);

    service.import_file(daily.id, earlier.as_bytes()).await.unwrap();
    let ImportOutcome::Imported(report) = service.import_file(daily.id, CAMT).await.unwrap() else {
        panic!()
    };

    assert_eq!((report.added, report.kept), (1, 2));
    let between =
        service.transactions(daily.id, Some(day("2026-11-26")), Some(day("2026-11-26"))).await.unwrap();
    assert_eq!(between.unwrap().len(), 1, "both days of a range are included");
    assert!(
        store.account(daily.id).unwrap().unwrap().data_arrived.is_some(),
        "the import records when data arrived"
    );
}

#[tokio::test]
async fn an_import_is_refused_for_another_account_another_source_or_another_currency() {
    let (service, store) = service();
    let other = account(&service, Some("NL99TEST0000000001")).await;
    assert_eq!(service.import_file(other.id, CAMT).await.unwrap(), ImportOutcome::OtherAccount);

    let synced =
        service.add_account(draft(None, AccountSource::Extension("acme".into()))).await.unwrap().unwrap();
    assert_eq!(service.import_file(synced.id, CAMT).await.unwrap(), ImportOutcome::NotFromFiles);

    let mut dollars = draft(None, AccountSource::TransactionFiles);
    dollars.currency = "USD".into();
    let dollars = service.add_account(dollars).await.unwrap().unwrap();
    assert_eq!(service.import_file(dollars.id, CAMT).await.unwrap(), ImportOutcome::OtherCurrency);

    assert_eq!(
        service.import_file(MoneyAccountId::mint(), CAMT).await.unwrap(),
        ImportOutcome::UnknownAccount
    );
    for refused in [other.id, synced.id, dollars.id] {
        assert!(store.transactions(refused, None, None).unwrap().is_empty());
    }
}

#[tokio::test]
async fn an_account_needs_a_name_a_currency_and_an_iban_of_its_own() {
    let (service, _) = service();
    let mut blank = draft(None, AccountSource::User);
    blank.name = "  ".into();
    assert_eq!(service.add_account(blank).await.unwrap(), Err(AccountRefusal::BlankName));
    let mut euro = draft(None, AccountSource::User);
    euro.currency = "euro".into();
    assert_eq!(service.add_account(euro).await.unwrap(), Err(AccountRefusal::Currency));

    let first = account(&service, Some("nl02test0123456789")).await;
    assert_eq!(first.iban.as_deref(), Some("NL02TEST0123456789"));
    assert_eq!(first.currency, "EUR");
    assert_eq!(
        service.add_account(draft(Some("NL02 TEST 0123 4567 89"), AccountSource::User)).await.unwrap(),
        Err(AccountRefusal::IbanTaken)
    );
    let listed: Vec<MoneyAccountId> = service.accounts().await.unwrap().iter().map(|a| a.id).collect();
    assert_eq!(listed, [first.id]);
}

mod sync {
    use std::sync::Mutex;

    use async_trait::async_trait;
    use pa_application::feature::{BankSyncFeature, Feature, FieldInput, Refusal, Stage};
    use pa_application::port::outbound::{
        ExtensionDescription, ExtensionError, ExtensionStorage, MoneyExtension, RemoteBookings,
        RemoteMoneyAccount,
    };
    use pa_application::service::MoneySync;
    use pa_domain::money::BankSyncSettings;
    use pa_domain::money::TransactionFields;

    use super::*;

    /// A bank with one active account, one closed one, and payments 1 to 3 on the first; it records each read.
    struct Bank {
        reads: Mutex<Vec<(String, Option<String>, NaiveDate)>>,
        payments: Mutex<Vec<u64>>,
        forgotten: Mutex<usize>,
    }

    fn remote(id: &str, iban: &str, active: bool) -> RemoteMoneyAccount {
        RemoteMoneyAccount {
            id: id.into(),
            name: format!("Account {id}"),
            kind: AccountKind::Checking,
            currency: "EUR".into(),
            iban: Some(iban.into()),
            balance_cents: Some(50_000),
            active,
        }
    }

    #[async_trait]
    impl MoneyExtension for Bank {
        async fn accounts(&self) -> Result<Vec<RemoteMoneyAccount>, ExtensionError> {
            Ok(vec![remote("11", "NL02TEST0123456789", true), remote("12", "NL03TEST0123456789", false)])
        }

        async fn bookings(
            &self,
            account: &str,
            since: Option<&str>,
            from: NaiveDate,
        ) -> Result<RemoteBookings, ExtensionError> {
            self.reads.lock().unwrap().push((account.into(), since.map(String::from), from));
            let since: u64 = since.map(|s| s.parse().unwrap()).unwrap_or(0);
            let new: Vec<u64> =
                self.payments.lock().unwrap().iter().copied().filter(|id| *id > since).collect();
            Ok(RemoteBookings {
                bookings: new
                    .iter()
                    .map(|id| TransactionFields {
                        booked: day("2026-11-20"),
                        amount_cents: -100 * *id as i64,
                        currency: "EUR".into(),
                        description: "Same text every time".into(),
                        bank_reference: Some(id.to_string()),
                        ..TransactionFields::default()
                    })
                    .collect(),
                point: new.iter().max().map(|id| id.to_string()).or(Some(since.to_string())),
            })
        }

        fn forget(&self) -> Result<(), pa_application::port::outbound::StoreError> {
            *self.forgotten.lock().unwrap() += 1;
            Ok(())
        }
    }

    fn sync(store: &SqliteStore, bank: &Arc<Bank>) -> MoneySync {
        let clock = Arc::new(SteppingClock::starting_at("2026-12-01T08:00:00Z".parse().unwrap()));
        let description = ExtensionDescription { id: "acme".into(), name: "Acme Bank".into() };
        let storage = ExtensionStorage::new(Arc::new(store.clone()), "acme");
        MoneySync::new(Arc::new(store.clone()), description, bank.clone(), storage, clock)
    }

    fn bank() -> Arc<Bank> {
        Arc::new(Bank {
            reads: Mutex::default(),
            payments: Mutex::new(vec![1, 2, 3]),
            forgotten: Mutex::default(),
        })
    }

    #[tokio::test]
    async fn a_kept_account_gets_a_year_of_bookings_then_only_what_is_new() {
        let store = SqliteStore::open_in_memory().unwrap();
        let bank = bank();
        let sync = sync(&store, &bank);

        let kept = sync.keep(&["11".into()]).await.unwrap();
        let account = &kept.kept[0];
        assert_eq!(account.source, AccountSource::Extension("acme".into()));
        assert_eq!(account.external_id.as_deref(), Some("11"));
        assert_eq!(account.bank.as_deref(), Some("Acme Bank"));

        let first = sync.run().await.unwrap();
        bank.payments.lock().unwrap().push(4);
        let second = sync.run().await.unwrap();
        let third = sync.run().await.unwrap();

        assert_eq!((first.accounts, first.added), (1, 3));
        assert_eq!(second.added, 1);
        assert_eq!(third.added, 0);
        let reads = bank.reads.lock().unwrap().clone();
        assert_eq!(reads[0], ("11".into(), None, day("2025-12-01")), "the first read goes a year back");
        assert_eq!(reads[1].1.as_deref(), Some("3"));
        assert_eq!(reads[2].1.as_deref(), Some("4"));
        assert_eq!(store.transactions(account.id, None, None).unwrap().len(), 4);
        let held = store.account(account.id).unwrap().unwrap();
        assert_eq!(held.balance_cents, Some(50_000));
        assert!(held.data_arrived.is_some());
    }

    #[tokio::test]
    async fn after_erase_everything_the_next_sync_brings_the_transactions_back() {
        let store = SqliteStore::open_in_memory().unwrap();
        let bank = bank();
        let sync = sync(&store, &bank);
        let account = sync.keep(&["11".into()]).await.unwrap().kept.remove(0);
        sync.run().await.unwrap();

        pa_application::port::outbound::PersonalDataStore::erase_personal_data(&store).unwrap();
        assert!(store.transactions(account.id, None, None).unwrap().is_empty());
        assert_eq!(store.account(account.id).unwrap().unwrap().balance_cents, None);

        assert_eq!(sync.run().await.unwrap().added, 3);
    }

    #[tokio::test]
    async fn keep_skips_what_is_kept_closed_unknown_or_has_the_iban_of_another_account() {
        let store = SqliteStore::open_in_memory().unwrap();
        let sync = sync(&store, &bank());
        sync.keep(&["11".into()]).await.unwrap();

        let again = sync.keep(&["11".into(), "12".into(), "99".into()]).await.unwrap();

        assert!(again.kept.is_empty());
        assert_eq!(again.already, ["11"]);
        assert_eq!(again.inactive, ["12"]);
        assert_eq!(again.unknown, ["99"]);
    }

    #[tokio::test]
    async fn an_account_fed_by_files_keeps_its_iban_because_one_account_has_one_source() {
        let (files, store) = super::service();
        super::account(&files, Some("NL02TEST0123456789")).await;

        let taken = sync(&store, &bank()).keep(&["11".into()]).await.unwrap();

        assert_eq!(taken.taken, ["11"]);
        assert_eq!(store.accounts().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_sync_runs_on_its_own_only_when_on_with_a_key_and_the_interval_passed() {
        let store = SqliteStore::open_in_memory().unwrap();
        let bank = bank();
        let sync = sync(&store, &bank);
        sync.keep(&["11".into()]).await.unwrap();
        assert_eq!(sync.settings().unwrap(), BankSyncSettings::default());

        sync.run_if_due().await;
        assert!(bank.reads.lock().unwrap().is_empty(), "off and without a key");

        sync.set_token(Some(" key ")).unwrap();
        sync.save_settings(&BankSyncSettings { on: true, confirmed: true, interval_minutes: 15 }).unwrap();
        sync.run_if_due().await;
        assert_eq!(bank.reads.lock().unwrap().len(), 1);
        assert_eq!(
            sync.last().unwrap().outcome,
            Ok(pa_application::service::MoneySyncReport { accounts: 1, added: 3 })
        );

        sync.run_if_due().await;
        assert_eq!(bank.reads.lock().unwrap().len(), 1, "the interval has not passed");
    }

    #[tokio::test]
    async fn a_released_account_keeps_its_transactions_and_takes_files_from_then_on() {
        let store = SqliteStore::open_in_memory().unwrap();
        let sync = sync(&store, &bank());
        let account = sync.keep(&["11".into()]).await.unwrap().kept.remove(0);
        sync.run().await.unwrap();

        assert_eq!(sync.release(&["11".into()]).unwrap(), 1);

        let held = store.account(account.id).unwrap().unwrap();
        assert_eq!(held.source, AccountSource::TransactionFiles);
        assert_eq!(held.external_id, None);
        assert_eq!(store.sync_point(account.id).unwrap(), None);
        assert_eq!(store.transactions(account.id, None, None).unwrap().len(), 3);
        assert!(sync.kept().unwrap().is_empty());
        assert_eq!(sync.run().await.unwrap().accounts, 0);
    }

    #[tokio::test]
    async fn removing_the_key_makes_the_extension_forget_what_it_keeps() {
        let store = SqliteStore::open_in_memory().unwrap();
        let bank = bank();
        let sync = sync(&store, &bank);
        sync.set_token(Some("key")).unwrap();
        assert!(sync.token_stored().unwrap());

        sync.set_token(None).unwrap();

        assert!(!sync.token_stored().unwrap());
        assert_eq!(*bank.forgotten.lock().unwrap(), 1);
    }

    fn input(key: &str, value: Option<&str>, values: Option<&[&str]>) -> FieldInput {
        FieldInput {
            key: key.into(),
            value: value.map(String::from),
            values: values.map(|v| v.iter().map(|s| s.to_string()).collect()),
        }
    }

    #[tokio::test]
    async fn the_feature_names_the_bank_it_is_given_and_keeps_the_accounts_chosen() {
        let store = SqliteStore::open_in_memory().unwrap();
        let bank = bank();
        let feature = BankSyncFeature::new(Arc::new(sync(&store, &bank)), None);
        assert_eq!(feature.description().id, "acme-money");
        assert_eq!(feature.description().name, "Acme Bank accounts");
        assert!(feature.description().crosses);
        assert_eq!(feature.detail().await.unwrap().state.stage, Stage::NotSetUp);

        assert_eq!(feature.set_secret("token", "key").await.unwrap(), Ok(()));
        assert_eq!(feature.detail().await.unwrap().state.stage, Stage::Ready);
        assert_eq!(feature.act("read-accounts", None).await.unwrap(), Ok(()));
        let detail = feature.detail().await.unwrap();
        let accounts = detail.fields.iter().find(|f| f.key == "accounts").unwrap();
        assert_eq!(accounts.options.len(), 2);

        let closed = feature.save(&[input("accounts", None, Some(&["12"]))]).await.unwrap();
        assert!(matches!(closed, Err(Refusal::Invalid { .. })), "a closed account cannot be kept");
        let slow = feature.save(&[input("interval", Some("2"), None)]).await.unwrap();
        assert!(matches!(slow, Err(Refusal::Invalid { .. })));

        let saved = feature
            .save(&[input("accounts", None, Some(&["11"])), input("interval", Some("30"), None)])
            .await;
        assert_eq!(saved.unwrap(), Ok(()));
        assert_eq!(store.accounts().unwrap().len(), 1);
        assert_eq!(store.bank_sync_settings("acme").unwrap().interval_minutes, 30);

        assert_eq!(feature.switch(true).await.unwrap(), Ok(()));
        assert!(matches!(feature.set_secret("token", "other").await.unwrap(), Err(Refusal::Conflict { .. })));
        assert_eq!(feature.act("sync", None).await.unwrap(), Ok(()));
        let detail = feature.detail().await.unwrap();
        assert!(detail.state.on && detail.state.confirmed);
        assert_eq!(detail.state.status.as_deref(), Some("Last Sync: 3 new payments in 1 accounts."));

        assert_eq!(feature.switch(false).await.unwrap(), Ok(()));
        assert_eq!(feature.save(&[input("accounts", None, Some(&[]))]).await.unwrap(), Ok(()));
        assert_eq!(store.accounts().unwrap()[0].source, AccountSource::TransactionFiles);
    }
}

#[test]
fn an_ing_csv_signs_each_amount_by_its_af_bij_column() {
    let file = TransactionFiles.read(include_bytes!("fixtures/money/ing.csv")).unwrap();

    assert_eq!(file.format, TransactionFileFormat::Csv("ing"));
    assert_eq!(file.iban.as_deref(), Some("NL02TEST0123456789"));
    let [salary, groceries] = file.bookings.as_slice() else { panic!("two rows") };
    assert_eq!((salary.amount_cents, groceries.amount_cents), (250_000, -4210));
    assert_eq!(salary.booked, day("2026-11-25"));
    assert_eq!(groceries.counterparty_name.as_deref(), Some("Groceries & More"));
    assert_eq!(groceries.kind.as_deref(), Some("Betaalautomaat"));
    assert_eq!(groceries.balance_after_cents, Some(255_790));
}

#[test]
fn a_rabobank_csv_keys_each_booking_by_its_sequence_number_and_joins_the_descriptions() {
    let file = TransactionFiles.read(include_bytes!("fixtures/money/rabobank.csv")).unwrap();

    assert_eq!(file.format, TransactionFileFormat::Csv("rabobank"));
    let [salary, groceries] = file.bookings.as_slice() else { panic!("two rows") };
    assert_eq!(salary.description, "Salary November");
    assert_eq!(salary.bank_reference.as_deref(), Some("000000000000000101"));
    assert_eq!(groceries.amount_cents, -4210);
    assert_eq!(groceries.currency, "EUR");
    let keys = pa_domain::money::keyed(MoneyAccountId::mint(), file.bookings);
    assert_eq!(keys[0].key, "ref:000000000000000101");
}
