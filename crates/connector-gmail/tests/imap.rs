//! ADR 0089: the same nine tools with an app password, the Connector binary over MCP against a fake IMAP server. Only
//! labels, two flags, the label "Assistant" and a move into or out of Spam change anything.

mod support;

use std::collections::BTreeSet;

use serde_json::{Value, json};
use support::connector::{BINARY, ConnectorProcess};
use support::imap::{ADDRESS, ALL, APP_PASSWORD, FakeImap, JUNK};

async fn started() -> (FakeImap, ConnectorProcess) {
    let imap = FakeImap::start().await;
    let connector = ConnectorProcess::start_imap(&imap).await;
    (imap, connector)
}

fn ids(hits: &Value) -> Vec<&str> {
    hits.as_array().unwrap().iter().map(|hit| hit["id"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn a_search_gives_the_newest_mail_first_with_the_ids_of_the_gmail_api_and_pages_through() {
    let (imap, mut connector) = started().await;

    let hits = connector.call("search_messages", json!({ "query": "in:inbox" })).await.json();
    assert_eq!(ids(&hits), ["1c", "1a"]);
    let keys: BTreeSet<&str> = hits[0].as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, BTreeSet::from(["id", "thread_id", "from", "subject", "date", "snippet"]));
    assert_eq!(hits[0]["thread_id"], "11c");
    assert_eq!(hits[0]["from"], "Fake Sender <fake.sender@example.invalid>");
    assert_eq!(hits[0]["date"], "Mon, 5 Oct 2026 09:00:00 +0000");
    assert_eq!(hits[0]["snippet"], "The invented invoice INV-28 is due) on Friday.");

    let mut seen = Vec::new();
    let mut token = String::new();
    loop {
        let page = connector
            .call("search_messages", json!({ "query": "x", "max_results": 3, "page_token": token }))
            .await
            .json();
        seen.extend(ids(&page["messages"]).into_iter().map(str::to_string));
        match page["next_page_token"].as_str() {
            Some(next) => token = next.to_string(),
            None => break,
        }
    }
    assert_eq!(seen, ["1d", "1c", "1b", "1a"]);
    let bad = connector.call("search_messages", json!({ "query": "x", "page_token": "after-1" })).await;
    assert!(bad.is_error);
    assert!(imap.writes().is_empty());
    assert!(imap.state().commands.iter().all(|c| !c.starts_with("SELECT")), "reading opens read-only");
    connector.close().await;
}

#[tokio::test]
async fn a_query_is_data_whatever_is_in_it_and_spam_is_searched_when_the_user_asks_for_it() {
    let (imap, mut connector) = started().await;

    let query = "caf\u{e9} \" {3}\r\na9 LOGOUT";
    assert!(!connector.call("search_messages", json!({ "query": query })).await.is_error);
    let searches = |imap: &FakeImap| {
        imap.state().commands.iter().filter(|c| c.contains("RAW")).cloned().collect::<Vec<_>>()
    };
    assert_eq!(searches(&imap), ["UID SEARCH CHARSET UTF-8 X-GM-RAW <caf\u{e9} \" {3}  a9 LOGOUT>"]);

    let spam = connector.call("search_messages", json!({ "query": "in:spam" })).await.json();
    assert_eq!(ids(&spam), ["2a"]);
    connector.close().await;
}

#[tokio::test]
async fn get_message_reads_the_headers_the_body_and_where_the_mail_is_without_marking_it_read() {
    let (imap, mut connector) = started().await;

    let mail = connector.call("get_message", json!({ "id": "1a" })).await.json();
    assert_eq!(mail["body"].as_str().unwrap().trim(), "The invented invoice INV-26 is due) on Friday.");
    assert_eq!(mail["to"], ADDRESS);
    assert_eq!(
        mail["authentication_results"],
        json!(["mx.google.com; dmarc=pass header.from=example.invalid", "evil.example; dmarc=fail"])
    );
    assert_eq!(mail["unsubscribe_link"], "https://example.invalid/u?u=1");
    let mut places = Vec::new();
    for id in ["1a", "1b", "1d", "2a", "3a"] {
        let mail = connector.call("get_message", json!({ "id": id })).await.json();
        places.push((mail["in_inbox"] == true, mail["archived"] == true, mail["in_spam"] == true));
    }
    let neither = (false, false, false);
    assert_eq!(places, [(true, false, false), (false, true, false), neither, (false, false, true), neither]);

    let missing = connector.call("get_message", json!({ "id": "ffff" })).await;
    assert_eq!((missing.is_error, missing.text.as_str()), (true, "Gmail answered HTTP 404"));
    let before = imap.state().commands.len();
    for bad in ["m-1", "mail-work_1-ab", "mail-1a", "+1a", "1A", "", "11111111111111111", "1 (BODY[])"] {
        assert_eq!(
            connector.call("get_message", json!({ "id": bad })).await.text,
            "id is not a Gmail message id"
        );
    }
    assert_eq!(imap.state().commands.len(), before);
    assert!(imap.state().commands.iter().filter(|c| c.contains("BODY")).all(|c| c.contains("BODY.PEEK[]")));
    assert!(imap.writes().is_empty());
    connector.close().await;
}

#[tokio::test]
async fn labels_are_listed_by_their_readable_name_and_changed_by_name_with_stars_and_unread_as_flags() {
    let (imap, mut connector) = started().await;

    let labels = connector.call("list_labels", json!({})).await.json();
    let user: Vec<&str> = labels
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["type"] == "user")
        .map(|l| l["name"].as_str().unwrap())
        .collect();
    assert_eq!(user, ["Paid", "Tom & Co/Caf\u{e9}"], "a label called \\Trash cannot pass for Gmail's own");

    let change = json!({ "message_id": "1c", "add": ["Tom & Co/Caf\u{e9}", "STARRED"], "remove": ["IMPORTANT", "UNREAD"] });
    connector.call("modify_labels", change).await.json();
    let mail = imap.mail(0x1c);
    assert_eq!(mail.labels, ["\\Inbox", "Tom &- Co/Caf&AOk-"]);
    assert_eq!(mail.flags, ["\\Flagged", "\\Seen"]);

    let writes = imap.writes().len();
    for refused in ["\\Trash", "INBOX", "SENT", "DRAFT", "TRASH", "SPAM", "Nope"] {
        let result = connector.call("modify_labels", json!({ "message_id": "1c", "add": [refused] })).await;
        assert!(result.is_error && result.text.starts_with("a label name is"), "{refused}: {}", result.text);
    }
    assert_eq!(imap.writes().len(), writes);
    connector.close().await;
}

#[tokio::test]
async fn a_mail_is_archived_and_put_back_and_one_in_trash_spam_or_drafts_is_not() {
    let (imap, mut connector) = started().await;

    connector.call("archive_message", json!({ "message_id": "1a" })).await.json();
    assert!(imap.mail(0x1a).labels.is_empty());
    connector.call("unarchive_message", json!({ "message_id": "1a" })).await.json();
    assert_eq!(imap.mail(0x1a).labels, ["\\Inbox"]);
    assert_eq!(
        imap.writes(),
        [
            r#"UID STORE 11 -X-GM-LABELS.SILENT ("\\Inbox")"#,
            r#"UID STORE 11 +X-GM-LABELS.SILENT ("\\Inbox")"#
        ]
    );
    for id in ["1d", "2a", "3a"] {
        let refused = connector.call("unarchive_message", json!({ "message_id": id })).await;
        assert_eq!(refused.text, "the mail is in Trash, Spam or Drafts, not archived");
    }
    assert_eq!(imap.writes().len(), 2);
    connector.close().await;
}

#[tokio::test]
async fn a_mail_is_reported_as_spam_and_back_by_a_move_and_keeps_its_id() {
    let (imap, mut connector) = started().await;

    connector.call("report_spam", json!({ "message_id": "1a" })).await.json();
    assert_eq!(imap.mail(0x1a).folder, JUNK);
    connector.call("report_spam", json!({ "message_id": "1a" })).await.json();
    connector.call("unreport_spam", json!({ "message_id": "1a" })).await.json();
    assert_eq!((imap.mail(0x1a).folder, imap.mail(0x1a).labels), (ALL, vec!["\\Inbox".to_string()]));
    let refused = connector.call("unreport_spam", json!({ "message_id": "1a" })).await;
    assert_eq!(refused.text, "the mail is not in Spam");
    assert_eq!(imap.writes(), [r#"UID MOVE 11 "[Gmail]/Spam""#, r#"UID MOVE 15 "INBOX""#]);
    connector.close().await;
}

#[tokio::test]
async fn the_label_assistant_is_created_once_and_a_failure_after_that_is_not_a_refusal() {
    let (imap, mut connector) = started().await;

    let gone = connector.call("label_assistant", json!({ "message_id": "ffff" })).await;
    assert_eq!(gone.text, "Gmail answered HTTP 404");
    assert!(imap.writes().is_empty(), "nothing is created for a mail that is gone");
    connector.call("label_assistant", json!({ "message_id": "1a" })).await.json();
    connector.call("label_assistant", json!({ "message_id": "1b" })).await.json();
    assert_eq!(imap.mail(0x1b).labels, ["Paid", "Assistant"]);
    assert_eq!(imap.writes().iter().filter(|c| *c == r#"CREATE "Assistant""#).count(), 1);

    imap.state().refuse = Some("UID STORE".into());
    let failed = connector.call("label_assistant", json!({ "message_id": "1c" })).await;
    assert_eq!(failed.text, "Gmail or the token endpoint sent something this connector could not use");
    connector.close().await;
}

#[tokio::test]
async fn one_login_serves_every_call_and_an_ended_connection_is_opened_again() {
    let (imap, mut connector) = started().await;

    connector.call("list_labels", json!({})).await.json();
    connector.call("search_messages", json!({ "query": "x" })).await.json();
    assert_eq!(imap.state().logins, 1);
    imap.state().hang_up = true;
    connector.call("search_messages", json!({ "query": "x" })).await.json();
    assert_eq!(imap.state().logins, 2);
    connector.close().await;
}

#[tokio::test]
async fn a_refused_password_is_told_apart_from_a_server_that_asks_to_come_back_later() {
    let (imap, mut connector) = started().await;
    imap.state().login = "another".into();

    let refused = connector.call("search_messages", json!({ "query": "x" })).await;
    assert_eq!(refused.text, "Google refused the sign-in");
    imap.state().refusal = "[ALERT] Too many simultaneous connections. (Failure)".into();
    let later = connector.call("search_messages", json!({ "query": "x" })).await;
    assert_eq!(later.text, "could not reach Gmail or the token endpoint");
    connector.close().await;
}

/// Runs the program to its end, with what it wrote to stdout and stderr.
async fn run(arguments: &[&str], environment: &[(&str, &str)]) -> (Option<i32>, String, String) {
    let mut command = tokio::process::Command::new(BINARY);
    let output =
        command.args(arguments).env_clear().envs(environment.iter().copied()).output().await.unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_string();
    (output.status.code(), text(&output.stdout), text(&output.stderr))
}

#[tokio::test]
async fn login_only_tries_the_password_and_needs_all_mail() {
    let imap = FakeImap::start().await;
    let url = imap.url();
    let environment =
        [("GMAIL_ADDRESS", ADDRESS), ("GMAIL_APP_PASSWORD", APP_PASSWORD), ("GMAIL_IMAP_URL", url.as_str())];
    assert_eq!(run(&["login"], &environment).await.1, r#"{"ok":true}"#);
    assert_eq!(imap.state().commands, [r#"LIST "" "*""#]);
    imap.state().login = "another".into();
    assert_eq!(run(&["login"], &environment).await.1, r#"{"error":"Google refused the sign-in"}"#);
}

/// The backend shows the error next to the field `about` names. None of the texts says Google or repeats what was entered.
#[tokio::test]
async fn the_login_of_a_mail_account_says_which_entry_was_refused_and_why() {
    let imap = FakeImap::start_plain().await;
    let url = imap.url();
    let login = async |host: &str, password: &str, url: &str| {
        let environment = [
            ("MAIL_ACCOUNT", "mail-work"),
            ("MAIL_ADDRESS", ADDRESS),
            ("MAIL_PASSWORD", password),
            ("MAIL_IMAP_HOST", host),
            ("MAIL_IMAP_URL", url),
        ];
        let (_, answer, stderr) = run(&["login"], &environment).await;
        for said in [&answer, &stderr] {
            assert!(
                !said.contains(password) && !said.contains(ADDRESS) && !said.contains("Google"),
                "{said}"
            );
        }
        let answer: serde_json::Value = serde_json::from_str(&answer).unwrap();
        (answer["about"].as_str().unwrap_or("ok").to_string(), answer["error"].as_str().map(str::to_string))
    };
    let host = "imap.example.org";

    assert_eq!(login(host, APP_PASSWORD, &url).await, ("ok".into(), None));
    assert_eq!(imap.state().commands, [r#"LIST "" "*""#], "a login reads no mail");
    let (about, refused) = login(host, "a-wrong-password", &url).await;
    assert_eq!(about, "password");
    assert!(refused.unwrap().starts_with("The server refused the address or the password."));
    let (about, unreachable) = login(host, APP_PASSWORD, "imap://127.0.0.1:1").await;
    assert_eq!(about, "server");
    assert!(unreachable.unwrap().starts_with("The server could not be reached."));
    let logins = imap.state().logins;
    for (host, why) in [
        ("10.0.0.1", "Enter the name of the server, such as imap.example.org, without a port."),
        ("mail", "Enter the name of the server, such as imap.example.org, without a port."),
        ("imap.example.org:993", "Enter the name of the server, such as imap.example.org, without a port."),
    ] {
        assert_eq!(login(host, APP_PASSWORD, &url).await, ("server".into(), Some(why.into())), "{host}");
    }
    assert_eq!(imap.state().logins, logins, "a name that cannot be used is not asked");
}

/// Google shows the app password in groups of 4 letters.
#[tokio::test]
async fn the_login_of_a_second_gmail_account_takes_a_password_with_spaces_and_needs_all_mail() {
    let imap = FakeImap::start().await;
    let url = imap.url();
    let login = async |host: &str, password: &str| {
        let environment = [
            ("MAIL_ACCOUNT", "mail-work"),
            ("MAIL_ADDRESS", ADDRESS),
            ("MAIL_PASSWORD", password),
            ("MAIL_IMAP_HOST", host),
            ("MAIL_IMAP_URL", url.as_str()),
        ];
        let answer: Value = serde_json::from_str(&run(&["login"], &environment).await.1).unwrap();
        (answer["about"].as_str().unwrap_or("ok").to_string(), answer["error"].to_string())
    };
    for host in ["imap.gmail.com", "imap.googlemail.com"] {
        assert_eq!(login(host, "abcd efgh ijkl mnop").await.0, "ok", "{host}");
    }
    let (about, why) = login("imap.gmail.com", "a-wrong-password").await;
    assert!(about == "password" && why.contains("apppasswords"), "{why}");
    let plain = FakeImap::start_plain().await;
    let hidden = plain.state().plain.take();
    imap.state().plain = hidden;
    let (about, why) = login("imap.gmail.com", APP_PASSWORD).await;
    assert!(about == "server" && why.contains("All Mail"), "{why}");
}

#[tokio::test]
async fn the_process_refuses_two_kinds_of_credentials_and_any_other_server_without_repeating_them() {
    let password = [("GMAIL_ADDRESS", ADDRESS), ("GMAIL_APP_PASSWORD", APP_PASSWORD)];
    let both = [password.as_slice(), &[("GMAIL_REFRESH_TOKEN", "token")]].concat();
    assert_eq!(run(&[], &both).await.0, Some(2));
    for url in ["imaps://imap.example.com", "imap://10.0.0.1:143", "imap://127.0.0.1:1@evil.example:143"] {
        let (code, _, stderr) = run(&[], &[password.as_slice(), &[("GMAIL_IMAP_URL", url)]].concat()).await;
        assert_eq!(code, Some(2));
        assert!(
            stderr.contains("GMAIL_IMAP_URL") && !stderr.contains(APP_PASSWORD) && !stderr.contains("evil")
        );
    }
}
