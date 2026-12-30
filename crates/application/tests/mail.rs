//! The Mail tab reads the mailbox through the Gmail Connector for the user (ADR 0034).

use std::sync::Arc;

use pa_application::port::inbound::{Mail, MailAccount, MailListRefused};
use pa_application::port::outbound::{MAIL_NOT_FOUND, MAIL_SEARCH_REFUSALS};
use pa_application::service::MailService;
use pa_application::testing::{Fakes, StubConnector};
use pa_domain::connector::{ApprovalChoice, ConnectorTool, ToolKind};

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
    assert!(mail.search("", None).await.unwrap().messages.is_empty());
    assert_eq!(mail.message("m1").await.unwrap(), None);
}

#[tokio::test]
async fn a_search_calls_the_search_lookup_lists_the_inbox_for_a_blank_query_and_skips_malformed_hits() {
    let fakes = Fakes::new().with_gmail();
    let gmail = fakes.gmail.clone().unwrap();
    let app = app(fakes);

    let found = app.services.mail.search("  ", None).await.unwrap();

    assert_eq!(found.messages.len(), 1);
    assert_eq!((found.messages[0].id.as_str(), found.messages[0].subject.as_str()), ("m1", "Viewing"));
    assert_eq!((found.next, found.capped), (None, false));
    assert_eq!(
        gmail.calls(),
        vec![(
            "search_messages".to_string(),
            r#"{"max_results":25,"page_token":"","query":"in:inbox"}"#.to_string()
        )]
    );
}

#[tokio::test]
async fn a_search_reads_pages_of_25_and_stops_at_the_200_most_recent_and_says_so() {
    let fakes = Fakes::new().with_gmail_mails(500);
    let gmail = fakes.gmail.clone().unwrap();
    let app = app(fakes);
    let mail = &app.services.mail;

    let (mut read, mut after, mut pages) = (0, None::<String>, 0);
    let mut capped;
    loop {
        let page = mail.search("from:anna", after.as_deref()).await.unwrap();
        read += page.messages.len();
        pages += 1;
        capped = page.capped;
        after = page.next;
        if after.is_none() {
            break;
        }
    }

    assert_eq!((read, pages, capped), (200, 8, true));
    assert!(gmail.calls().iter().all(|(tool, _)| tool == "search_messages"));
    assert_eq!(gmail.calls().len(), 8);
    let past = mail.search("from:anna", Some("200:after-200")).await.unwrap();
    assert_eq!((past.messages.len(), past.capped), (0, true));
    assert_eq!(gmail.calls().len(), 8, "a read past the cap asks the Connector for nothing");
}

#[tokio::test]
async fn a_mailbox_of_exactly_200_is_not_capped_and_the_last_page_is_cut_to_the_cap() {
    let fakes = Fakes::new().with_gmail_mails(200);
    let app = app(fakes);
    let mut after = None::<String>;
    let mut read = 0;
    let mut capped;
    loop {
        let page = app.services.mail.search("x", after.as_deref()).await.unwrap();
        read += page.messages.len();
        capped = page.capped;
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    assert_eq!((read, capped), (200, false));
}

#[tokio::test]
async fn a_forged_after_that_is_not_a_count_starts_again_from_the_newest_mail() {
    let fakes = Fakes::new().with_gmail();
    let gmail = fakes.gmail.clone().unwrap();
    let app = app(fakes);

    app.services.mail.search("x", Some("not-a-count")).await.unwrap();

    assert_eq!(gmail.calls()[0].1, r#"{"max_results":25,"page_token":"","query":"x"}"#);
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
async fn a_read_mail_carries_its_thread_id_and_authentication_results() {
    let app = app(Fakes::new().with_gmail());

    let found = app.services.mail.message("m7").await.unwrap().unwrap();

    assert_eq!(found.id, "m7");
    assert_eq!(found.thread_id, "t-m7");
    assert_eq!(found.authentication_results.len(), 1);
    assert!(found.authentication_results[0].starts_with("mx.google.com;"));
}

#[tokio::test]
async fn the_reads_write_no_approval_and_no_disclosure() {
    let fakes = Fakes::new().with_gmail();
    let store = fakes.store.clone();
    let app = app(fakes);

    app.services.mail.search("from:anna", None).await.unwrap();

    use pa_application::port::outbound::DisclosureStore;
    assert!(store.all().unwrap().is_empty());
}

/// Gmail next to the mail account `mail-work`, here with the two Lookups only.
fn two_accounts() -> (Fakes, Arc<StubConnector>) {
    let tool = |name: &str| ConnectorTool {
        name: name.into(),
        description: String::new(),
        parameters_schema: "{}".into(),
        kind: ToolKind::Lookup,
        choices: vec![ApprovalChoice::Once],
        editable: false,
    };
    let work = StubConnector::with_tools("mail-work", vec![tool("search_messages"), tool("get_message")]);
    let mut fakes = Fakes::new().with_gmail();
    let work = Arc::new(work);
    fakes.connectors.push(work.clone());
    (fakes, work)
}

#[tokio::test]
async fn each_mail_account_is_listed_with_what_it_can_do_and_read_through_its_own_connector() {
    let (fakes, work) = two_accounts();
    let gmail = fakes.gmail.clone().unwrap();
    let app = app(fakes);
    let mail = &app.services.mail;

    let accounts = mail.accounts();
    let ids: Vec<&str> = accounts.iter().map(|account| account.id.as_str()).collect();
    assert_eq!(ids, ["gmail", "mail-work"]);
    assert_eq!(accounts[0].name, "Gmail");
    assert_eq!(
        accounts[1],
        MailAccount {
            id: "mail-work".into(),
            name: "work".into(),
            address: None,
            labels: false,
            archive: false,
            spam: false
        }
    );

    *work.result.lock().unwrap() =
        Some(r#"{"messages":[{"id":"mail-work_1-a","subject":"Hi"}],"next_page_token":"7"}"#.into());
    let page = mail.list("mail-work", "", None).await.unwrap();
    assert_eq!((page.messages[0].id.as_str(), page.next.as_deref()), ("mail-work_1-a", Some("1:7")));
    *work.result.lock().unwrap() = Some(r#"{"id":"mail-work_1-a","subject":"Hi"}"#.into());
    assert_eq!(mail.message("mail-work_1-a").await.unwrap().unwrap().subject, "Hi");
    let called: Vec<String> = work.calls().iter().map(|(tool, _)| tool.clone()).collect();
    assert_eq!(called, ["search_messages", "get_message"]);
    assert!(gmail.calls().is_empty());

    mail.list("gmail", "from:anna", None).await.unwrap();
    mail.search("from:anna", None).await.unwrap();
    assert_eq!(gmail.calls().len(), 2, "a search that names no account reads Gmail");
    assert_eq!(work.calls().len(), 2);
}

/// Gmail's own check of an id takes these too, so it must never see them.
#[tokio::test]
async fn a_mail_or_a_list_of_an_unknown_account_is_unavailable_and_reaches_no_connector() {
    let (fakes, work) = two_accounts();
    let gmail = fakes.gmail.clone().unwrap();
    let app = app(fakes);
    let mail = &app.services.mail;

    for id in ["mail-home_1-a", "mail-", "mail-WORK_1-a", "mail-workx_1-a", "mail-_1", "mail-a-b"] {
        assert!(mail.message(id).await.is_err(), "{id}");
    }
    for account in ["mail-home", "", "stub", "vault", "GMAIL"] {
        assert!(
            matches!(mail.list(account, "", None).await, Err(MailListRefused::Unavailable(_))),
            "{account}"
        );
    }
    assert!(gmail.calls().is_empty() && work.calls().is_empty());
}

#[tokio::test]
async fn a_search_the_account_does_not_take_and_a_mail_that_is_gone_are_told_apart_from_a_failure() {
    let (fakes, work) = two_accounts();
    let app = app(fakes);
    let mail = &app.services.mail;

    for refusal in MAIL_SEARCH_REFUSALS {
        *work.error.lock().unwrap() = Some(refusal.into());
        let refused = mail.list("mail-work", "from:anna", None).await;
        assert_eq!(refused, Err(MailListRefused::Query(refusal)));
    }
    *work.error.lock().unwrap() = Some(MAIL_NOT_FOUND.into());
    assert_eq!(mail.message("mail-work_1-a").await.unwrap(), None);
    *work.error.lock().unwrap() = Some("down".into());
    assert!(mail.message("mail-work_1-a").await.is_err());
}
