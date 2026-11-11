//! The Mail tab reads the mailbox through the Gmail Connector for the user (ADR 0034).

use std::sync::Arc;

use pa_application::port::inbound::Mail;
use pa_application::service::MailService;
use pa_application::testing::Fakes;

struct App {
    services: Services,
}

struct Services {
    mail: Arc<MailService>,
}

fn app(fakes: Fakes) -> App {
    App { services: Services { mail: Arc::new(MailService::new(&fakes.ports().connectors)) } }
}

#[tokio::test]
async fn without_the_gmail_connector_the_mailbox_is_off_and_reads_nothing() {
    let app = app(Fakes::new());
    let mail = &app.services.mail;

    assert!(!mail.configured());
    assert!(mail.labels().await.unwrap().is_empty());
    assert!(mail.search("", 10).await.unwrap().is_empty());
    assert_eq!(mail.message("m1").await.unwrap(), None);
}

#[tokio::test]
async fn a_search_calls_the_search_lookup_lists_the_inbox_for_a_blank_query_and_skips_malformed_hits() {
    let fakes = Fakes::new().with_gmail();
    let gmail = fakes.gmail.clone().unwrap();
    let app = app(fakes);

    let hits = app.services.mail.search("  ", 99).await.unwrap();

    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].id.as_str(), hits[0].subject.as_str()), ("m1", "Viewing"));
    assert_eq!(
        gmail.calls(),
        vec![("search_messages".to_string(), r#"{"max_results":25,"query":"in:inbox"}"#.to_string())]
    );
}

#[tokio::test]
async fn a_message_and_the_labels_are_read_whole() {
    let app = app(Fakes::new().with_gmail());
    let mail = &app.services.mail;

    let found = mail.message("m1").await.unwrap().unwrap();
    assert_eq!(
        (found.to.as_str(), found.body.as_str(), found.truncated),
        ("me@example.com", "See you at 14:00", true)
    );
    let labels = mail.labels().await.unwrap();
    assert_eq!(
        labels.iter().map(|l| (l.name.as_str(), l.kind.as_str())).collect::<Vec<_>>(),
        [("INBOX", "system"), ("Houses", "user")]
    );
}

#[tokio::test]
async fn the_reads_write_no_approval_and_no_disclosure() {
    let fakes = Fakes::new().with_gmail();
    let store = fakes.store.clone();
    let app = app(fakes);

    app.services.mail.search("from:anna", 5).await.unwrap();

    use pa_application::port::outbound::DisclosureStore;
    assert!(store.all().unwrap().is_empty());
}
