//! The acts of a mail account at an IMAP server, through the real `connector-gmail` program against a fake server. A
//! call that changed nothing is told apart from one that may have been made.

use std::path::PathBuf;

use pa_adapters::outbound::connector::{ImapMailConnector, MailAccountEntry};
use pa_application::port::outbound::{
    CONNECTOR_REFUSED, Connector, MAIL_NOT_FOUND, MAIL_SEARCH_REFUSALS, MAIL_SEARCH_REFUSED,
    MAIL_SIGN_IN_REFUSED,
};
use pa_domain::connector::{ApprovalChoice, ToolKind};
use serde_json::{Value, json};

#[allow(dead_code)]
#[path = "../../connector-gmail/tests/support/imap.rs"]
mod fake_imap;
use fake_imap::FakeImap;

/// The Connector program cargo builds in an ancestor of this test's binary, as in `gmail_connector.rs`.
fn connector_program() -> PathBuf {
    let here = std::env::current_exe().unwrap();
    here.ancestors()
        .map(|dir| dir.join("connector-gmail"))
        .find(|program| program.is_file())
        .expect("build the Connector first: cargo build --bin connector-gmail")
}

fn account(imap: &FakeImap, password: &str) -> ImapMailConnector {
    account_at("imap.example.org", imap, password)
}

fn account_at(server: &str, imap: &FakeImap, password: &str) -> ImapMailConnector {
    let entry = MailAccountEntry {
        name: "work".into(),
        address: fake_imap::ADDRESS.into(),
        server: server.into(),
        password: password.into(),
    };
    let program = connector_program().to_string_lossy().to_string();
    ImapMailConnector::new(program, entry, Some(&imap.url())).unwrap()
}

const ACTS: [&str; 4] = ["archive_message", "unarchive_message", "report_spam", "unreport_spam"];

#[tokio::test]
async fn the_account_offers_two_lookups_and_the_four_acts_and_never_always_to_the_model() {
    let tools = account(&FakeImap::start_plain().await, "x").tools();
    let of = |kind| -> Vec<String> {
        tools.iter().filter(|tool| tool.kind == kind).map(|tool| tool.name.clone()).collect()
    };
    assert_eq!(of(ToolKind::Lookup), ["search_messages", "get_message"]);
    assert_eq!(of(ToolKind::OutwardAct), ACTS);
    let mut acts = tools.iter().filter(|tool| tool.kind == ToolKind::OutwardAct);
    assert!(acts.all(|tool| !tool.offered().contains(&ApprovalChoice::Always)));
}

/// The model reads the terms that work in the tool, and the same ones when it writes another.
#[tokio::test]
async fn the_search_tool_names_every_term_and_a_refused_search_does_too() {
    let account = account(&FakeImap::start_plain().await, fake_imap::APP_PASSWORD);
    let tools = account.tools();
    let refused = account.call("search_messages", r#"{"query":"has:attachment"}"#).await.unwrap_err().0;
    assert_eq!(refused, MAIL_SEARCH_REFUSED);
    let terms = [
        "from:",
        "to:",
        "subject:",
        "is:unread",
        "is:read",
        "newer_than:7d",
        "older_than:7d",
        "OR",
        "\"a phrase\"",
    ];
    for term in terms.into_iter().chain(["inbox", "sent", "archive", "spam", "trash", "Without in:"]) {
        let schema: Value = serde_json::from_str(&tools[0].parameters_schema).unwrap();
        assert!(schema["properties"]["query"]["description"].as_str().unwrap().contains(term), "{term}");
        assert!(refused.contains(term), "{term}");
    }
    assert!(account.call("search_messages", r#"{"query":"from:fake.sender is:unread"}"#).await.is_ok());
}

/// The user and the model read the program's own sentence. The one for a slow search is in the program's own tests.
#[tokio::test]
async fn a_search_in_a_folder_the_account_does_not_have_says_which_one() {
    let imap = FakeImap::start_plain().await;
    imap.state().plain = Some(Vec::new());
    let account = account(&imap, fake_imap::APP_PASSWORD);
    for name in ["archive", "spam", "sent", "trash"] {
        let query = json!({ "query": format!("in:{name}") }).to_string();
        let refused = account.call("search_messages", &query).await.unwrap_err().0;
        assert!(refused.contains(&format!("in:{name} ")), "{refused}");
        assert!(MAIL_SEARCH_REFUSALS.contains(&refused.as_str()), "{refused}");
    }
    let program = std::fs::read_to_string("../connector-gmail/src/imap_plain.rs").unwrap();
    assert!(program.contains(MAIL_SEARCH_REFUSALS[1]), "both sides have the same text");
}

#[tokio::test]
async fn an_act_that_changed_nothing_is_a_refusal_and_any_other_failure_may_have_been_made() {
    let imap = FakeImap::start_plain().await;
    let account = account(&imap, fake_imap::APP_PASSWORD);
    let list = account.call("search_messages", r#"{"query":"in:inbox"}"#).await.unwrap();
    let id = serde_json::from_str::<Value>(&list).unwrap()[0]["id"].clone();
    let message = json!({ "message_id": id }).to_string();
    let error = async |tool: &str, arguments: &str| account.call(tool, arguments).await.unwrap_err().0;

    assert_eq!(error("unreport_spam", r#"{"message_id":"1a"}"#).await, CONNECTOR_REFUSED);
    assert_eq!(error("modify_labels", &message).await, CONNECTOR_REFUSED);
    assert_eq!(error("delete_message", &message).await, CONNECTOR_REFUSED);
    let folders = imap.state().plain.replace(Vec::new());
    assert_eq!(error("archive_message", &message).await, CONNECTOR_REFUSED);
    imap.state().plain = folders;
    imap.state().no_move = true;
    assert_eq!(error("archive_message", &message).await, CONNECTOR_REFUSED);
    imap.state().no_move = false;

    // The server says no to the move itself, or a check before it fails: the adapter does not claim that nothing changed.
    imap.state().refuse = Some("UID MOVE".into());
    assert_ne!(error("archive_message", &message).await, CONNECTOR_REFUSED);

    account.call("report_spam", &message).await.unwrap();
    assert_eq!(error("archive_message", &message).await, CONNECTOR_REFUSED, "a mail in Spam is not archived");
    account.call("unreport_spam", &message).await.unwrap();
    account.call("archive_message", &message).await.unwrap();
    assert_eq!(error("unreport_spam", &message).await, CONNECTOR_REFUSED, "it is not in Spam");

    imap.state().mails.clear();
    assert_eq!(error("archive_message", &message).await, CONNECTOR_REFUSED);
    let id = json!({ "id": id }).to_string();
    assert_eq!(error("get_message", &id).await, MAIL_NOT_FOUND, "a read says that the mail is gone");
}

#[tokio::test]
async fn an_act_with_a_password_the_server_does_not_take_says_that_the_sign_in_was_refused() {
    let imap = FakeImap::start_plain().await;
    let refused = account(&imap, "wrong")
        .call("archive_message", r#"{"message_id":"mail-work_1-00000000000000000000000000000000"}"#)
        .await
        .unwrap_err();
    assert_eq!(refused.0, MAIL_SIGN_IN_REFUSED);
    let read = account(&imap, "wrong").call("search_messages", r#"{"query":"in:inbox"}"#).await.unwrap_err();
    assert_eq!(read.0, MAIL_SIGN_IN_REFUSED);
}

/// A second Gmail account (ADR 0101): Gmail's own search and archive, with ids that name the account.
#[tokio::test]
async fn an_account_at_gmails_server_reads_and_archives_as_gmail_with_ids_of_its_own() {
    let imap = FakeImap::start().await;
    let account = account_at("imap.gmail.com", &imap, fake_imap::APP_PASSWORD);
    let read = async |tool: &str, arguments: Value| -> Value {
        serde_json::from_str(&account.call(tool, &arguments.to_string()).await.unwrap()).unwrap()
    };
    let error = async |tool: &str, id: &str| {
        let argument = if tool == "get_message" { "id" } else { "message_id" };
        account.call(tool, &json!({ argument: id }).to_string()).await.unwrap_err().0
    };

    let page =
        read("search_messages", json!({ "query": "in:inbox", "max_results": 1, "page_token": "" })).await;
    let hit = &page["messages"][0];
    assert_eq!((&hit["id"], &hit["thread_id"]), (&json!("mail-work_1c"), &json!("mail-work_11c")));
    assert!(page["next_page_token"].is_string());
    let mail = read("get_message", json!({ "id": "mail-work_1a" })).await;
    assert_eq!((&mail["id"], &mail["in_inbox"]), (&json!("mail-work_1a"), &json!(true)));
    assert_eq!((&mail["authentication_results"], &mail["unsubscribe_link"]), (&json!([]), &Value::Null));

    let message = json!({ "message_id": "mail-work_1a" });
    for (act, key, value) in [
        ("archive_message", "in_inbox", false),
        ("unarchive_message", "in_inbox", true),
        ("report_spam", "in_spam", true),
        ("unreport_spam", "in_spam", false),
    ] {
        assert_eq!(read(act, message.clone()).await, json!({ "id": "mail-work_1a", key: value }), "{act}");
    }
    assert_eq!(imap.writes().len(), 4);

    assert_eq!(error("get_message", "mail-work_ff").await, MAIL_NOT_FOUND);
    for (act, id) in [
        ("archive_message", "mail-work_ff"),
        ("archive_message", "1a"),
        ("archive_message", "mail-home_1a"),
        ("archive_message", "mail-work_1-00000000000000000000000000000000"),
        ("unarchive_message", "mail-work_3a"),
        ("unreport_spam", "mail-work_1a"),
        ("label_assistant", "mail-work_1a"),
    ] {
        assert_eq!(error(act, id).await, CONNECTOR_REFUSED, "{act} {id}");
    }

    // The user hid the folders from IMAP. The text says how to show them again.
    imap.state().plain = Some(Vec::new());
    imap.state().hang_up = true;
    for (query, hidden) in [("in:inbox", MAIL_SEARCH_REFUSALS[6]), ("in:spam", MAIL_SEARCH_REFUSALS[7])] {
        let refused = account.call("search_messages", &json!({ "query": query }).to_string()).await;
        assert_eq!(refused.unwrap_err().0, hidden);
    }
    assert_eq!(error("report_spam", "mail-work_1a").await, CONNECTOR_REFUSED);
    assert_eq!(imap.writes().len(), 4, "a refused act changes nothing");
}
