//! The bunq Extension against bunq's own sandbox (`public-api.sandbox.bunq.com`), not a stand-in. It runs only when
//! asked: `BUNQ_SANDBOX_API_KEY=<key> cargo test -p pa-extension-bunq --test bunq_sandbox -- --ignored --nocapture`.
//! A sandbox key comes from `POST /v1/sandbox-user-person`; it reaches a test user with no real money. Set
//! `BUNQ_SANDBOX_ANY_ADDRESS=1` where requests leave from more than one address. Money for the test user comes from a
//! request to `sugardaddy@bunq.com`, which the sandbox pays at once.

use std::sync::Arc;

use chrono::{Duration, Utc};
use pa_application::port::outbound::{ExtensionStorage, ExtensionStore, MoneyExtension, TOKEN_KEY};
use pa_application::testing::InMemoryStore;
use pa_extension_bunq::{BunqConfig, BunqExtension};

#[tokio::test]
#[ignore = "reaches bunq's sandbox; needs BUNQ_SANDBOX_API_KEY"]
async fn the_extension_registers_and_reads_at_bunqs_sandbox() {
    let key = std::env::var("BUNQ_SANDBOX_API_KEY").expect("BUNQ_SANDBOX_API_KEY");
    let store = Arc::new(InMemoryStore::default());
    store.set("bunq", TOKEN_KEY, &key).unwrap();
    // The sandbox leaves this machine from more than one address in some networks.
    let any_address = std::env::var("BUNQ_SANDBOX_ANY_ADDRESS").is_ok();
    let config =
        BunqConfig { url: "https://public-api.sandbox.bunq.com".into(), pause_ms: 1100, any_address };
    let bunq =
        BunqExtension::new(&config, ExtensionStorage::new(store.clone(), "bunq"), store.clone()).unwrap();

    let accounts = bunq.accounts().await.unwrap();
    println!("accounts: {}", accounts.len());
    for account in &accounts {
        println!(
            "  id {} {:?} {} iban set: {} balance: {:?} active: {}",
            account.id,
            account.kind,
            account.currency,
            account.iban.is_some(),
            account.balance_cents,
            account.active
        );
    }
    assert!(!accounts.is_empty(), "a sandbox user has an account");

    let from = (Utc::now() - Duration::days(365)).date_naive();
    let read = bunq.bookings(&accounts[0].id, None, from).await.unwrap();
    println!("bookings: {}, point: {:?}", read.bookings.len(), read.point);
    for booking in read.bookings.iter().take(5) {
        println!("  {} {} {} {:?}", booking.booked, booking.amount_cents, booking.currency, booking.kind);
    }
    let again = bunq.bookings(&accounts[0].id, read.point.as_deref(), from).await.unwrap();
    assert!(again.bookings.is_empty(), "nothing is new right after a read");
    assert_eq!(again.point, read.point);
}
