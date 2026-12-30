//! ADR 0022, ADR 0089: the Connector reaches only Google's Gmail and OAuth hosts, through one HTTP module, and Gmail's
//! IMAP server, through one IMAP module. Not covered: libraries
//! that open their own connections, and a base URL overridden by an environment variable at start-up.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use pa_connector_gmail::config::{DEFAULT_GMAIL_BASE_URL, DEFAULT_OAUTH_BASE_URL, IMAP_HOST, IMAP_PORT};
use regex::Regex;

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

/// Every source file of the Connector, by its path under `src/`, with its text.
fn main_sources() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&root, &mut files);
    assert!(!files.is_empty());
    files
        .into_iter()
        .map(|file| {
            let name = file.strip_prefix(&root).unwrap().to_string_lossy().to_string();
            (name, std::fs::read_to_string(&file).unwrap())
        })
        .collect()
}

fn source(name: &str) -> String {
    main_sources().into_iter().find(|(file, _)| file == name).unwrap().1
}

#[test]
fn only_the_http_module_uses_an_http_client_and_only_the_imap_connection_opens_a_socket() {
    let outbound = ["reqwest", "TcpStream", "UdpSocket", "hyper", "ureq", "std::net", "rustls"];

    let found: Vec<String> = main_sources()
        .into_iter()
        .filter(|(file, _)| file != "http.rs" && file != "imap_connection.rs")
        .flat_map(|(file, text)| {
            outbound.into_iter().filter(move |p| text.contains(p)).map(move |p| format!("{file} uses {p}"))
        })
        .collect();

    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn the_only_hosts_written_in_the_source_are_gmail_the_token_endpoint_and_the_consent_page_plus_the_loopback_redirect()
 {
    let host = Regex::new(r"https?://([A-Za-z0-9.-]+)").unwrap();

    let hosts: BTreeSet<String> = main_sources()
        .iter()
        .flat_map(|(_, text)| host.captures_iter(text).map(|c| c[1].to_string()).collect::<Vec<_>>())
        .collect();

    let expected = [
        "gmail.googleapis.com",
        "oauth2.googleapis.com",
        "accounts.google.com",
        "www.googleapis.com",
        "127.0.0.1",
    ];
    assert_eq!(hosts, expected.into_iter().map(str::to_string).collect());
}

#[test]
fn the_consent_page_host_and_the_scope_url_appear_only_in_the_consent_flow_which_never_contacts_them() {
    let outside: Vec<String> = main_sources()
        .into_iter()
        .filter(|(file, text)| {
            file != "consent.rs"
                && (text.contains("accounts.google.com") || text.contains("www.googleapis.com"))
        })
        .map(|(file, _)| file)
        .collect();

    assert!(outside.is_empty(), "{outside:?}");
}

#[test]
fn the_http_module_sends_get_and_post_only_and_only_the_gmail_module_posts_to_gmail_to_the_modify_path_of_one_message()
 {
    let transport = source("http.rs");
    for verb in [".put(", ".delete(", ".patch(", ".head(", ".request(", "Method::"] {
        assert!(!transport.contains(verb), "http.rs uses {verb}");
    }

    let posting: Vec<String> = main_sources()
        .into_iter()
        .filter(|(file, text)| file != "http.rs" && text.contains("post_json"))
        .map(|(file, _)| file)
        .collect();
    assert_eq!(posting, ["gmail.rs"]);

    let gmail = source("gmail.rs");
    assert_eq!(gmail.matches("http.post_json(").count(), 1);
    assert_eq!(
        Regex::new(r"/gmail/v1/users/me/messages/\{\w+\}/modify").unwrap().find_iter(&gmail).count(),
        1
    );
    // ADR 0075: the one other write creates the label "Assistant", with a name fixed in the source.
    assert_eq!(gmail.matches("self.post(").count(), 2);
    assert_eq!(gmail.matches("\"/gmail/v1/users/me/labels\"").count(), 2, "one read, one creation");
    assert_eq!(gmail.matches("\"name\": ASSISTANT_LABEL").count(), 1);
}

#[test]
fn the_default_base_urls_are_the_real_google_hosts() {
    assert_eq!(DEFAULT_GMAIL_BASE_URL, "https://gmail.googleapis.com");
    assert_eq!(DEFAULT_OAUTH_BASE_URL, "https://oauth2.googleapis.com");
}

#[test]
fn the_connector_depends_on_no_crate_of_the_backend() {
    let manifest = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    let dependencies = manifest.split_once("[dependencies]").unwrap().1;

    assert!(!dependencies.contains("pa-"), "the Connector is a program of its own");
}

/// ADR 0089: the IMAP module connects in two places: this machine, for a fake server, and the one server of its
/// configuration, on port 993, inside TLS with the platform's check of certificates. With an app password that server is
/// Gmail's.
#[test]
fn the_imap_connection_goes_to_its_one_server_over_checked_tls_or_to_this_machine() {
    let connection = source("imap_connection.rs");
    assert!(!connection.contains("reqwest"));
    assert_eq!(connection.matches("TcpStream::connect(").count(), 2);
    assert_eq!(connection.matches("TcpStream::connect((\"127.0.0.1\", port))").count(), 1);
    assert_eq!(connection.matches("TcpStream::connect((config.host.as_str(), IMAP_PORT))").count(), 1);
    assert_eq!(connection.matches("ServerName::try_from(config.host.clone())").count(), 1);
    assert_eq!(source("config.rs").matches("host: IMAP_HOST.into()").count(), 1);
    assert_eq!(connection.matches(".with_platform_verifier()").count(), 1);
    assert!(!connection.contains("dangerous") && !connection.contains("with_root_certificates"));
    assert_eq!((IMAP_HOST, IMAP_PORT), ("imap.gmail.com", 993));
    let elsewhere = |name: &str| {
        main_sources()
            .iter()
            .filter(|(file, text)| file != "imap_connection.rs" && text.contains(name))
            .count()
    };
    assert_eq!(
        (elsewhere("IMAP_HOST"), elsewhere("imap.gmail.com")),
        (1, 1),
        "only config.rs names the host"
    );
}

/// ADR 0089: an app password allows everything, so the commands are the control. The list of `Command` is every command
/// there is, none of them deletes, purges, stores or sends a mail, and a move goes to Spam or the inbox only.
#[test]
fn the_imap_commands_cannot_delete_purge_store_or_send_a_mail() {
    let connection = strip_comments(&source("imap_connection.rs"));
    let connection = connection.split("#[cfg(test)]").next().unwrap().to_string();
    let verbs: BTreeSet<String> = Regex::new(r#""((?:UID )?[A-Z]{4,}) ?"#)
        .unwrap()
        .captures_iter(&connection)
        .map(|c| c[1].to_string())
        .collect();
    let expected = [
        "AUTHENTICATE",
        "CAPABILITY",
        "CREATE",
        "EXAMINE",
        "LIST",
        "NOOP",
        "SELECT",
        "UID FETCH",
        "UID MOVE",
        "UID SEARCH",
        "UID STORE",
        // Not commands: the words of a search, of a line, of a refused login and of what a server can do.
        "AUTH",
        "FETCH",
        "FROM",
        "INUSE",
        "LIMIT",
        "SEARCH",
        "SUBJECT",
        "TEXT",
        "UNAVAILABLE",
    ];
    assert_eq!(verbs, expected.into_iter().map(str::to_string).collect());

    let imap = strip_comments(&source("imap.rs"));
    let imap = imap.split("#[cfg(test)]").next().unwrap();
    for (file, text) in [("imap_connection.rs", connection.as_str()), ("imap.rs", imap)] {
        for refused in ["EXPUNGE", "Deleted", "APPEND", "COPY", "DELETE", "RENAME", "smtp", "SMTP", "CLOSE"] {
            assert!(!text.contains(refused), "{file} names {refused}");
        }
    }
    // The Trash folder is named to look a mail up there, and to leave it out of the user's labels.
    assert_eq!(imap.matches(r"\Trash").count(), 2);
    let moves: Vec<&str> =
        imap.lines().filter(|line| line.contains("Command::MoveTo")).map(str::trim).collect();
    assert_eq!(
        moves,
        [
            "session.run(Command::MoveTo { uid, folder: &folder }).await?;",
            "session.run(Command::MoveTo { uid, folder: INBOX_FOLDER }).await?;"
        ]
    );
    assert_eq!(imap.matches("let folder = session.folder(Place::Junk)?;").count(), 1);
    assert_eq!(imap.matches("Command::CreateLabel(ASSISTANT_LABEL)").count(), 1);
    assert_eq!(imap.matches("CreateLabel").count(), 1);
}

/// The one command that changes a mail account that is not Gmail is a move, and it goes to the inbox, the archive or Spam.
/// Every folder is opened read-only but the one a mail is moved from.
#[test]
fn a_mail_account_at_another_server_is_read_and_a_mail_is_moved_to_three_folders_only() {
    let plain = strip_comments(&source("imap_plain.rs"));
    let plain = plain.split("#[cfg(test)]").next().unwrap();
    let mut commands: Vec<&str> = Regex::new(r"Command::(\w+)")
        .unwrap()
        .captures_iter(plain)
        .map(|c| c.get(1).unwrap().as_str())
        .collect();
    commands.sort_unstable();
    assert_eq!(
        commands,
        [
            "Capability",
            "Identities",
            "MoveTo",
            "PlainMessage",
            "PlainSearch",
            "PlainSummaries",
            "Received",
            "ReceivedOn"
        ]
    );
    let targets: BTreeSet<&str> = Regex::new(r"self\.move_to\(message_id, &\[[^\]]*\], Place::(\w+),")
        .unwrap()
        .captures_iter(plain)
        .map(|c| c.get(1).unwrap().as_str())
        .collect();
    assert_eq!(targets, ["Archive", "Inbox", "Junk"].into());
    assert_eq!(plain.matches("self.move_to(").count(), 4, "each move names its folder as above");
    assert_eq!(
        plain.matches("find(session, &wanted, true)").count(),
        1,
        "a folder is written to for the move only"
    );
    assert_eq!(plain.matches(", true).await").count(), 1);
}

/// ADR 0066 and ADR 0078: INBOX is reachable only through `archive_message` and `unarchive_message`, and SPAM only
/// through `report_spam` and `unreport_spam`. No request adds or removes TRASH, SENT or DRAFT, and there is no send,
/// trash, draft or delete path. SENT appears nowhere in the code. TRASH and DRAFT appear only in `NOT_ARCHIVED`, and
/// the literal "SPAM" only in `const SPAM` and `NOT_ARCHIVED`, on two lines of gmail.rs. Every other mention of
/// `NOT_ARCHIVED` is `NOT_ARCHIVED.contains(`, which gives a bool, and one of those comparisons returns the refusal of
/// unarchive_message. The constant `SPAM` is named on exactly four lines: one in `report_spam` (the add), two in `unreport_spam` (the check
/// and the remove) and one in `is_in_spam`.
#[test]
fn the_connector_cannot_send_delete_or_touch_trash_spam_sent_or_draft() {
    let bare_message_path = Regex::new(r"messages/\{\w+\}\s*\x22").unwrap();
    let refused = ["\"TRASH\"", "\"SPAM\"", "\"SENT\"", "\"DRAFT\""];
    let list_line = "const NOT_ARCHIVED: [&str; 3] = [\"TRASH\", \"SPAM\", \"DRAFT\"];";
    let spam_line = "const SPAM: &str = \"SPAM\";";
    let shown_line = "const SYSTEM_LABELS: [&str; 6] = [\"INBOX\", \"STARRED\", \"IMPORTANT\", \"UNREAD\", \"SENT\", \"DRAFT\"];";
    for (file, text) in main_sources() {
        let code: Vec<&str> = text.lines().filter(|line| !line.trim_start().starts_with("//")).collect();
        let naming: Vec<&str> = code
            .iter()
            .copied()
            .filter(|line| refused.iter().any(|literal| line.contains(literal)))
            .collect();
        // ADR 0089: over IMAP the system labels are only listed, by the one use of this list.
        let expected: &[&str] = match file.as_str() {
            "gmail.rs" => &[spam_line, list_line],
            "imap.rs" => &[shown_line],
            _ => &[],
        };
        assert_eq!(
            naming.iter().map(|l| l.trim()).collect::<Vec<_>>(),
            expected,
            "{file} names a refused label"
        );
        let code = code.join("\n");
        for path in
            ["/send", "/trash", "/untrash", "/drafts", "batchDelete", "batchModify", "/import", "/insert"]
        {
            assert!(!code.contains(path), "{file} names {path}");
        }
        assert!(!bare_message_path.is_match(&code), "{file} names a bare message path");
        if file != "gmail.rs" {
            assert!(!code.contains("NOT_ARCHIVED"), "{file} reads the refusal list");
        }
    }
    assert_eq!(source("imap.rs").matches("SYSTEM_LABELS").count(), 2);
    let gmail = source("gmail.rs");
    assert_eq!(gmail.matches("\"INBOX\"").count(), 1, "INBOX is named once, for the two tools");
    assert_eq!(gmail.matches("http.post_json(").count(), 1);
    let mentions = gmail.matches("NOT_ARCHIVED").count();
    assert_eq!(gmail.matches("NOT_ARCHIVED.contains(").count(), mentions - 1, "the list is only compared");
    let refusal = Regex::new(r"NOT_ARCHIVED\.contains\([^;]*\{\s*return Err\(invalid\(").unwrap();
    assert_eq!(refusal.find_iter(&gmail).count(), 1, "the one use of the list returns the refusal");
    assert_eq!(
        spam_uses(&gmail),
        ["report_spam", "unreport_spam", "unreport_spam", "is_in_spam"],
        "each use of SPAM is one of the four intended"
    );
    let spam = Regex::new(r"\bSPAM\b").unwrap();
    for (file, text) in main_sources().iter().filter(|(file, _)| file != "gmail.rs") {
        assert!(!spam.is_match(&strip_comments(text)), "{file} names SPAM");
    }
}

fn strip_comments(text: &str) -> String {
    text.lines().filter(|line| !line.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
}

/// The function of each line of gmail.rs that names the constant `SPAM`, in file order, once for each line. The
/// `const SPAM` line and the `NOT_ARCHIVED` line are not uses.
fn spam_uses(gmail: &str) -> Vec<String> {
    let name = Regex::new(r"\bSPAM\b").unwrap();
    let mut current = String::new();
    let mut found: Vec<String> = Vec::new();
    for line in strip_comments(gmail).lines() {
        if let Some(function) = line.split("fn ").nth(1).filter(|_| !line.trim_start().starts_with("\"")) {
            current = function.split(['(', '<']).next().unwrap().to_string();
        }
        if name.is_match(line) && !line.starts_with("const SPAM") && !line.contains("NOT_ARCHIVED") {
            found.push(current.clone());
        }
    }
    found
}
