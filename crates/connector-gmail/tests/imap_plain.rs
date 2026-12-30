//! A mail account at any IMAP server: the Connector binary over MCP against a fake server without Gmail's extensions.
//! It lists the inbox, reads a mail and moves one between the inbox, the archive and Spam.

mod support;

use serde_json::{Value, json};
use support::connector::{BINARY, ConnectorProcess};
use support::imap::{ADDRESS, APP_PASSWORD, FakeImap, plain_mail};

const NOT_FOUND: &str = "That mail is not in this mail account any more.";

async fn started() -> (FakeImap, ConnectorProcess) {
    let imap = FakeImap::start_plain().await;
    let connector = ConnectorProcess::start_mail_account(&imap).await;
    (imap, connector)
}

async fn inbox(connector: &mut ConnectorProcess) -> Vec<Value> {
    let hits = connector.call("search_messages", json!({ "query": "in:inbox" })).await.json();
    hits.as_array().unwrap().clone()
}

fn move_to(imap: &FakeImap, subject: &str, folder: &'static str) {
    let mut state = imap.state();
    let mail = state.mails.iter_mut().find(|mail| mail.raw.contains(&format!("Subject: {subject}\r\n")));
    let mail = mail.unwrap();
    (mail.folder, mail.uid) = (folder, 40);
}

#[tokio::test]
async fn the_inbox_is_listed_newest_first_and_a_mail_keeps_its_id_after_a_move_and_a_restart() {
    let (imap, mut connector) = started().await;

    let hits = inbox(&mut connector).await;
    let subjects: Vec<&str> = hits.iter().map(|hit| hit["subject"].as_str().unwrap()).collect();
    assert_eq!(subjects, ["third", "second", "first"]);
    assert_eq!(hits[0]["from"], "Fake Sender <fake.sender@example.invalid>");
    assert_eq!(hits[0]["snippet"], "The invented text of third is due) on Friday.");
    for hit in &hits {
        let id = hit["id"].as_str().unwrap();
        assert!(id.starts_with("mail-work_") && id.len() <= 64, "{id}");
        assert!(id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'), "{id}");
        let mail = connector.call("get_message", json!({ "id": id })).await.json();
        assert_eq!((&mail["id"], &mail["subject"]), (&hit["id"], &hit["subject"]));
        assert_eq!(mail["thread_id"], hit["thread_id"]);
        assert_eq!((&mail["in_inbox"], &mail["in_spam"]), (&json!(true), &json!(false)));
        assert!(mail["body"].as_str().unwrap().contains("is due) on Friday."));
    }

    // Another program archives the first and calls the third spam; the Connector starts again in between.
    move_to(&imap, "first", "Archief");
    move_to(&imap, "third", "Ongewenst");
    connector.close().await;
    let mut connector = ConnectorProcess::start_mail_account(&imap).await;
    let archived = connector.call("get_message", json!({ "id": hits[2]["id"] })).await.json();
    assert_eq!((&archived["subject"], &archived["archived"]), (&json!("first"), &json!(true)));
    let spam = connector.call("get_message", json!({ "id": hits[0]["id"] })).await.json();
    let places = (&spam["in_inbox"], &spam["archived"], &spam["in_spam"]);
    assert_eq!(places, (&json!(false), &json!(false), &json!(true)));

    assert!(imap.writes().is_empty());
    assert!(imap.state().commands.iter().all(|c| !c.starts_with("SELECT")), "folders open read-only");
    assert!(imap.state().commands.iter().filter(|c| c.contains("BODY")).all(|c| c.contains("BODY.PEEK[")));
    connector.close().await;
}

#[tokio::test]
async fn the_inbox_is_read_in_pages() {
    let (_imap, mut connector) = started().await;
    let mut pages = Vec::new();
    let mut token = String::new();
    loop {
        let query = json!({ "query": "in:inbox", "max_results": 2, "page_token": token });
        let page = connector.call("search_messages", query).await.json();
        pages.push(page["messages"].as_array().unwrap().len());
        match page["next_page_token"].as_str() {
            Some(next) => token = next.to_string(),
            None => break,
        }
    }
    assert_eq!(pages, [2, 1]);
    connector.close().await;
}

/// The sender can write a header that says Google checked the mail.
#[tokio::test]
async fn the_headers_of_a_sender_check_and_an_unsubscribe_link_are_never_passed_on() {
    let (imap, mut connector) = started().await;
    assert!(imap.state().mails[0].raw.contains("Authentication-Results: mx.google.com; dmarc=pass"));

    for hit in inbox(&mut connector).await {
        let mail = connector.call("get_message", json!({ "id": hit["id"] })).await.json();
        assert_eq!((&mail["authentication_results"], &mail["unsubscribe_link"]), (&json!([]), &Value::Null));
    }
    connector.close().await;
}

/// Two mails that differ only in what the receiving server wrote are two mails, also within one second.
#[tokio::test]
async fn a_copy_a_sender_makes_of_a_mail_has_an_id_of_its_own() {
    let (imap, mut connector) = started().await;
    let copy = plain_mail(10, "INBOX", "third", "06-Oct-2026 00:10:00 +0200", "q9");
    imap.state().mails.push(copy);

    let hits = inbox(&mut connector).await;
    assert_eq!(hits.len(), 4);
    assert_eq!(hits[0]["subject"], hits[1]["subject"]);
    assert_ne!(hits[0]["id"], hits[1]["id"]);
    connector.close().await;
}

#[tokio::test]
async fn an_id_that_is_not_of_this_account_is_refused_without_a_question_to_the_server() {
    let (imap, mut connector) = started().await;
    let own = inbox(&mut connector).await[0]["id"].as_str().unwrap().to_string();
    let before = imap.state().commands.len();

    let other = own.replace("mail-work_", "mail-home_");
    let upper = own.replace("mail-work_", "MAIL-WORK_");
    for id in ["1a", "18c2f0a1b2c3d4e5", "", "mail-work_", "mail-work", "mail-work_+5-0", &other, &upper] {
        let refused = connector.call("get_message", json!({ "id": id })).await;
        assert_eq!((refused.is_error, refused.text.as_str()), (true, "id is not a mail of this account"));
    }
    assert_eq!(imap.state().commands.len(), before);
    connector.close().await;
}

#[tokio::test]
async fn an_empty_inbox_is_an_empty_list_and_a_mail_that_is_gone_is_told_apart_from_a_failure() {
    let (imap, mut connector) = started().await;
    let id = inbox(&mut connector).await[0]["id"].clone();
    imap.state().mails.clear();

    assert!(inbox(&mut connector).await.is_empty());
    let gone = connector.call("get_message", json!({ "id": id })).await;
    assert_eq!((gone.is_error, gone.text.as_str()), (true, NOT_FOUND));
    assert_eq!(imap.state().logins, 1, "neither ends the connection");
    connector.close().await;
}

const SEARCH_REFUSED: &str = "This mail account can be searched with words, \"a phrase\", from:, to:, subject:, \
is:unread, is:read, newer_than:7d, older_than:7d, OR, and in: with inbox, sent, archive, spam or trash. Without in:, it \
looks in the inbox, the archive and the sent mail.";

#[tokio::test]
async fn a_search_the_account_does_not_take_and_every_change_of_labels_is_refused_and_sends_nothing() {
    let (imap, mut connector) = started().await;
    let id = inbox(&mut connector).await[0]["id"].clone();
    let before = imap.state().commands.len();

    for query in ["has:attachment", "in:inbox label:x", "from:anna OR", "newer_than:2m", "\"open", "-anna"] {
        let refused = connector.call("search_messages", json!({ "query": query })).await;
        assert_eq!((refused.is_error, refused.text.as_str()), (true, SEARCH_REFUSED), "{query}");
    }
    for tool in ["list_labels", "modify_labels", "label_assistant"] {
        let refused = connector.call(tool, json!({ "message_id": id })).await;
        assert_eq!(
            (refused.is_error, refused.text.as_str()),
            (true, "This mail account does not offer that")
        );
    }
    assert_eq!(imap.state().commands.len(), before);
    connector.close().await;
}

/// A folder without a mark counts when it has the usual name.
#[tokio::test]
async fn a_mail_is_found_in_a_folder_called_archive_that_has_no_mark() {
    let (imap, mut connector) = started().await;
    let id = inbox(&mut connector).await[1]["id"].clone();
    connector.close().await;
    imap.state().plain = Some(vec![("", "INBOX.Archive".into())]);
    move_to(&imap, "second", "INBOX.Archive");

    let mut connector = ConnectorProcess::start_mail_account(&imap).await;
    let mail = connector.call("get_message", json!({ "id": id })).await.json();
    assert_eq!((&mail["subject"], &mail["archived"]), (&json!("second"), &json!(true)));
    connector.close().await;
}

/// Without a mark a folder counts by its usual name, whatever its case, also under the inbox.
#[tokio::test]
async fn a_folder_is_known_by_the_common_names_of_mail_servers() {
    let (imap, mut connector) = started().await;
    inbox(&mut connector).await;
    for (place, name) in [
        ("sent", "Sent"),
        ("sent", "Sent Items"),
        ("sent", "Sent Messages"),
        ("sent", "INBOX/sent mail"),
        ("trash", "Trash"),
        ("trash", "Deleted Items"),
        ("trash", "INBOX.Deleted Messages"),
        ("trash", "Bin"),
        ("spam", "Spam"),
        ("spam", "Junk E-mail"),
        ("spam", "JUNK EMAIL"),
        ("spam", "Inbox.Bulk Mail"),
        ("archive", "Archives"),
    ] {
        {
            let mut state = imap.state();
            state.plain = Some(vec![("", "Vrienden".into()), ("", name.into())]);
            let mail = state.mails.iter_mut().find(|mail| mail.folder != "INBOX").unwrap();
            mail.folder = name;
            // The Connector lists the folders again after the connection ended.
            state.hang_up = true;
        }
        assert_eq!(subjects(&mut connector, &format!("in:{place}")).await, ["older"], "{name}");
    }
    connector.close().await;
}

/// RFC 6154: a server may give the marks only to a client that asks for them.
#[tokio::test]
async fn the_marks_of_the_folders_are_asked_for_when_the_list_has_none() {
    let imap = FakeImap::start_plain().await;
    imap.state().marks_on_request = true;
    let mut connector = ConnectorProcess::start_mail_account(&imap).await;
    assert_eq!(subjects(&mut connector, "in:archive").await, ["older"]);
    assert_eq!(subjects(&mut connector, "in:spam").await, ["prize"]);
    connector.close().await;
}

/// A search in a folder the account does not have is never an empty list. A search without `in:` skips the folder.
#[tokio::test]
async fn a_search_in_a_folder_the_account_does_not_have_is_refused_and_names_it() {
    let (imap, mut connector) = started().await;
    let folders = imap.state().plain.replace(vec![("", "Vrienden".into())]);
    for name in ["archive", "sent", "spam", "trash"] {
        let refused = connector.call("search_messages", json!({ "query": format!("in:{name}") })).await;
        assert!(refused.is_error && refused.text.contains(&format!("in:{name} ")), "{}", refused.text);
    }
    assert_eq!(subjects(&mut connector, "example.invalid").await, ["third", "second", "first"]);
    // A folder the user made since then is used.
    imap.state().plain = folders;
    assert_eq!(subjects(&mut connector, "in:archive").await, ["older"]);
    assert_eq!(imap.state().logins, 1);
    connector.close().await;
}

/// The password is not sent to a server that does not say it takes one, such as outlook.office365.com.
#[tokio::test]
async fn a_server_that_takes_no_password_is_told_apart_from_a_wrong_password() {
    let imap = FakeImap::start_plain().await;
    imap.state().capabilities = "IMAP4rev1 LOGINDISABLED AUTH=XOAUTH2 SASL-IR".into();
    let login = tokio::process::Command::new(BINARY)
        .arg("login")
        .env_clear()
        .envs([
            ("MAIL_ACCOUNT", "mail-work"),
            ("MAIL_ADDRESS", ADDRESS),
            ("MAIL_PASSWORD", APP_PASSWORD),
            ("MAIL_IMAP_HOST", "imap.example.org"),
            ("MAIL_IMAP_URL", &imap.url()),
        ])
        .output()
        .await
        .unwrap();
    let answer: Value = serde_json::from_slice(&login.stdout).unwrap();
    assert_eq!(answer["about"], "server", "{answer}");
    assert!(answer["error"].as_str().unwrap().contains("does not take a password"), "{answer}");
    assert_eq!(imap.state().logins, 0);
}

/// Where the mail is, by what the Connector says and by the folder at the server.
async fn place(imap: &FakeImap, connector: &mut ConnectorProcess, id: &Value) -> (String, [bool; 3]) {
    let mail = connector.call("get_message", json!({ "id": id })).await.json();
    let subject = format!("Subject: {}\r\n", mail["subject"].as_str().unwrap());
    let folder = imap.state().mails.iter().find(|m| m.raw.contains(&subject)).unwrap().folder.to_string();
    (folder, ["in_inbox", "archived", "in_spam"].map(|flag| mail[flag].as_bool().unwrap()))
}

/// `test.archive-roundtrip`: each act moves the one mail, and the id of before the move still finds it.
#[tokio::test]
async fn a_mail_is_archived_and_reported_as_spam_and_each_is_undone_by_the_same_id() {
    let (imap, mut connector) = started().await;
    let id = inbox(&mut connector).await[1]["id"].clone();
    let (inbox, archive, junk) = ([true, false, false], [false, true, false], [false, false, true]);
    let steps = [
        ("archive_message", "Archief", archive, json!({ "id": id, "in_inbox": false })),
        ("unarchive_message", "INBOX", inbox, json!({ "id": id, "in_inbox": true })),
        ("report_spam", "Ongewenst", junk, json!({ "id": id, "in_spam": true })),
        ("unreport_spam", "INBOX", inbox, json!({ "id": id, "in_spam": false })),
        ("archive_message", "Archief", archive, json!({ "id": id, "in_inbox": false })),
        ("report_spam", "Ongewenst", junk, json!({ "id": id, "in_spam": true })),
    ];
    for (tool, folder, flags, answer) in steps {
        // The second time there is nothing left to do, and nothing is sent.
        for _ in 0..2 {
            assert_eq!(connector.call(tool, json!({ "message_id": id })).await.json(), answer, "{tool}");
        }
        assert_eq!(place(&imap, &mut connector, &id).await, (folder.to_string(), flags), "{tool}");
    }
    let writes = imap.writes();
    assert_eq!(writes.len(), 6, "{writes:?}");
    assert!(writes.iter().all(|command| command.starts_with("UID MOVE ")), "{writes:?}");
    assert_eq!(writes[0], "UID MOVE 7 \"Archief\"");
    assert_eq!(imap.state().mails.iter().filter(|m| m.folder == "INBOX").count(), 2, "the others stay");
    connector.close().await;
}

/// `test.no-archive-folder`: without the folder, or without MOVE, nothing that changes a mailbox is sent.
#[tokio::test]
async fn an_act_the_server_has_no_folder_or_no_move_for_is_refused_and_changes_nothing() {
    let (imap, mut connector) = started().await;
    let id = inbox(&mut connector).await[0]["id"].clone();
    let folders = imap.state().plain.clone();
    for (plain, no_move, why) in [
        (Some(vec![("", "Vrienden".to_string())]), false, "the mail account has no folder for that"),
        (folders, true, "the mail account cannot move a mail"),
    ] {
        {
            let mut state = imap.state();
            (state.plain, state.no_move) = (plain, no_move);
        }
        for tool in ["archive_message", "report_spam"] {
            let refused = connector.call(tool, json!({ "message_id": id })).await;
            assert_eq!((refused.is_error, refused.text.as_str()), (true, why), "{tool}");
        }
    }
    assert!(imap.writes().is_empty());
    assert_eq!(place(&imap, &mut connector, &id).await.0, "INBOX");
    connector.close().await;
}

/// Only a mail in the inbox, the archive or Spam is moved.
#[tokio::test]
async fn a_mail_in_another_folder_is_refused_and_is_not_called_archived() {
    let (imap, mut connector) = started().await;
    let id = inbox(&mut connector).await[2]["id"].clone();
    let act = |tool: &'static str| (tool, json!({ "message_id": id }));
    for folder in ["Verzonden", "Concepten", "Prullenbak"] {
        let marks = [("\\Drafts", "Concepten"), ("\\Trash", "Prullenbak"), ("\\Sent", "Verzonden")];
        let marks = marks.into_iter().chain([("\\Archive", "Archief"), ("\\Junk", "Ongewenst")]);
        imap.state().plain = Some(marks.map(|(mark, name)| (mark, name.to_string())).collect());
        move_to(&imap, "first", folder);
        for tool in ["archive_message", "unarchive_message", "report_spam", "unreport_spam"] {
            let (tool, arguments) = act(tool);
            let refused = connector.call(tool, arguments).await;
            let why = match tool {
                "unreport_spam" => "the mail is not in Spam",
                _ => "the mail is in a folder it is not moved from",
            };
            assert_eq!((refused.is_error, refused.text.as_str()), (true, why), "{tool} {folder}");
        }
        assert_eq!(place(&imap, &mut connector, &id).await, (folder.into(), [false; 3]));
    }
    move_to(&imap, "first", "Ongewenst");
    let (tool, arguments) = act("unarchive_message");
    assert!(connector.call(tool, arguments).await.is_error, "Move to inbox is not Not spam");
    move_to(&imap, "first", "Archief");
    let (tool, arguments) = act("unreport_spam");
    assert_eq!(connector.call(tool, arguments).await.text, "the mail is not in Spam");
    assert!(imap.writes().is_empty());
    connector.close().await;
}

/// The server said no to the move itself, or did not answer: the Connector does not say that nothing changed.
#[tokio::test]
async fn a_move_the_server_refuses_is_a_failure_and_not_a_refusal() {
    let (imap, mut connector) = started().await;
    let id = inbox(&mut connector).await[0]["id"].clone();
    imap.state().refuse = Some("UID MOVE".into());
    let failed = connector.call("archive_message", json!({ "message_id": id })).await;
    assert!(failed.is_error && failed.text.contains("could not use"), "{}", failed.text);

    let foreign = id.as_str().unwrap().replace("mail-work_", "mail-home_");
    let refused = connector.call("archive_message", json!({ "message_id": foreign })).await;
    assert_eq!(refused.text, "id is not a mail of this account");
    imap.state().mails.clear();
    let gone = connector.call("archive_message", json!({ "message_id": id })).await;
    assert_eq!(gone.text, NOT_FOUND);
    connector.close().await;
}

async fn subjects(connector: &mut ConnectorProcess, query: &str) -> Vec<String> {
    let hits = connector.call("search_messages", json!({ "query": query })).await.json();
    let subject = |hit: &Value| hit["subject"].as_str().unwrap().to_string();
    hits.as_array().unwrap().iter().map(subject).collect()
}

/// The mails of `start_plain`, a sent mail with an accent, and one mail that was read.
async fn searched() -> (FakeImap, ConnectorProcess) {
    let (imap, connector) = started().await;
    let mut sent = plain_mail(5, "Verzonden", "caf\u{e9} plans", " 5-Oct-2026 12:00:00 +0000", "q6");
    sent.raw = sent.raw.replacen("From: Fake Sender <fake.sender@", "From: Me <me@", 1);
    sent.raw = sent.raw.replacen("To: test.person@gmail.com", "To: Anna Bakker <anna@example.invalid>", 1);
    let mut state = imap.state();
    state.mails.push(sent);
    state.mails[1].flags.push("\\Seen".into());
    drop(state);
    (imap, connector)
}

/// `test.search-terms`, over the wire: each term finds what it says, in the folder it names or in the three folders.
#[tokio::test]
async fn each_search_term_finds_its_mails_newest_first_over_the_inbox_the_archive_and_sent() {
    let (imap, mut connector) = searched().await;
    for (query, found) in [
        ("example.invalid", &["third", "caf\u{e9} plans", "second", "first", "older"][..]),
        ("in:inbox", &["third", "second", "first"]),
        ("in:sent", &["caf\u{e9} plans"]),
        ("in:archive", &["older"]),
        ("in:spam", &["prize"]),
        ("in:inbox is:unread", &["third", "first"]),
        ("is:read", &["second"]),
        ("subject:second", &["second"]),
        ("from:fake.sender in:inbox subject:third", &["third"]),
        ("from:anna@example.invalid OR to:anna@example.invalid", &["caf\u{e9} plans"]),
        ("\"text of older\"", &["older"]),
        ("text of older", &["older"]),
        ("caf\u{e9} to:\"Anna Bakker\"", &["caf\u{e9} plans"]),
        ("older_than:0d is:read", &["second"]),
        ("newer_than:30000d is:read", &["second"]),
        ("newer_than:0d is:read older_than:9999d", &[]),
        ("nowhere", &[]),
    ] {
        assert_eq!(subjects(&mut connector, query).await, found, "{query}");
    }
    assert!(imap.writes().is_empty());
    let selected = imap.state().commands.iter().any(|command| command.starts_with("SELECT"));
    assert!(!selected, "a search opens folders read-only");
    connector.close().await;
}

/// The text of a search is a string of the command, never a part of it.
#[tokio::test]
async fn no_text_of_a_search_is_read_as_a_command() {
    let (imap, mut connector) = searched().await;
    let sent = |imap: &FakeImap| {
        let state = imap.state();
        state.commands.iter().rfind(|command| command.starts_with("UID SEARCH")).unwrap().clone()
    };
    for (query, command) in [
        ("in:inbox \"x\r\na9 LOGOUT\"", "UID SEARCH TEXT \"x  a9 LOGOUT\""),
        ("in:inbox a\\", "UID SEARCH TEXT \"a\\\\\""),
        ("in:inbox subject:\"x {9}\"", "UID SEARCH SUBJECT \"x {9}\""),
        ("in:inbox from:a OR to:b OR c d", "UID SEARCH OR FROM \"a\" OR TO \"b\" TEXT \"c\" TEXT \"d\""),
        (
            "in:inbox \u{e9}\\ a from:\u{fc}",
            "UID SEARCH CHARSET UTF-8 TEXT <\u{e9}\\> TEXT \"a\" FROM <\u{fc}>",
        ),
    ] {
        subjects(&mut connector, query).await;
        assert_eq!(sent(&imap), command, "{query}");
    }
    assert!(imap.writes().is_empty());
    connector.close().await;
}

/// A server need not take UTF-8 in a search: that is a failure, and the next search works.
#[tokio::test]
async fn a_server_that_refuses_the_charset_gives_a_failure_and_not_an_empty_list() {
    let (imap, mut connector) = searched().await;
    imap.state().refuse = Some("UID SEARCH CHARSET".into());
    let failed = connector.call("search_messages", json!({ "query": "caf\u{e9}" })).await;
    assert!(failed.is_error, "{}", failed.text);
    assert_eq!(subjects(&mut connector, "in:sent").await, ["caf\u{e9} plans"]);
    connector.close().await;
}

/// Every mail of the three folders comes once, whatever the page size, also when an old mail was put back in the inbox
/// and so has the highest number there.
#[tokio::test]
async fn a_search_over_three_folders_is_read_in_pages_without_a_gap_or_a_repeat() {
    let (imap, mut connector) = searched().await;
    let mut old = plain_mail(90, "INBOX", "back", "01-Jan-2020 10:00:00 +0000", "q9");
    old.raw = old.raw.replacen("text of", "words of", 1);
    imap.state().mails.push(old);
    for size in 1..=7 {
        let (mut pages, mut token) = (Vec::new(), String::new());
        loop {
            let query = json!({ "query": "example.invalid", "max_results": size, "page_token": token });
            let page = connector.call("search_messages", query).await.json();
            let hits = page["messages"].as_array().unwrap();
            pages.push(
                hits.iter().map(|hit| hit["subject"].as_str().unwrap().to_string()).collect::<Vec<_>>(),
            );
            match page["next_page_token"].as_str() {
                Some(next) => token = next.to_string(),
                None => break,
            }
        }
        assert!(pages.iter().rev().skip(1).all(|page| page.len() == size), "{size} {pages:?}");
        assert!(
            size < 2 || pages[0].contains(&"third".to_string()),
            "the newest is on the first page: {pages:?}"
        );
        let mut all = pages.concat();
        all.sort_unstable();
        assert_eq!(all, ["back", "caf\u{e9} plans", "first", "older", "second", "third"], "{size}");
    }
    let bad = json!({ "query": "x", "max_results": 2, "page_token": "7" });
    assert!(connector.call("search_messages", bad).await.is_error, "a token of another search");
    connector.close().await;
}
