//! ADR 0022: the Connector reaches only Google's Gmail and OAuth hosts, through one HTTP module. Not covered: libraries
//! that open their own connections, and a base URL overridden by an environment variable at start-up.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use pa_connector_gmail::config::{DEFAULT_GMAIL_BASE_URL, DEFAULT_OAUTH_BASE_URL};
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
fn only_the_http_module_uses_an_http_client_or_an_outbound_socket() {
    let outbound = ["reqwest", "TcpStream", "UdpSocket", "hyper", "ureq", "std::net"];

    let found: Vec<String> = main_sources()
        .into_iter()
        .filter(|(file, _)| file != "http.rs")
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

/// ADR 0066: INBOX is reachable only through `archive_message` and `unarchive_message`. No request adds or removes
/// TRASH, SPAM, SENT or DRAFT, and there is no send, trash, draft or delete path. SENT appears nowhere in the code. The
/// other three names appear only in `NOT_ARCHIVED`, on one line of gmail.rs, and every other mention of that list is `NOT_ARCHIVED.contains(`, which
/// gives a bool. So the names can only be compared, never go into a request. One of those comparisons returns the
/// refusal of unarchive_message.
#[test]
fn the_connector_cannot_send_delete_or_touch_trash_spam_sent_or_draft() {
    let bare_message_path = Regex::new(r"messages/\{\w+\}\s*\x22").unwrap();
    let refused = ["\"TRASH\"", "\"SPAM\"", "\"SENT\"", "\"DRAFT\""];
    let list_line = "const NOT_ARCHIVED: [&str; 3] = [\"TRASH\", \"SPAM\", \"DRAFT\"];";
    for (file, text) in main_sources() {
        let code: Vec<&str> = text.lines().filter(|line| !line.trim_start().starts_with("//")).collect();
        let naming: Vec<&str> = code
            .iter()
            .copied()
            .filter(|line| refused.iter().any(|literal| line.contains(literal)))
            .collect();
        let expected: &[&str] = if file == "gmail.rs" { &[list_line] } else { &[] };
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
    let gmail = source("gmail.rs");
    assert_eq!(gmail.matches("\"INBOX\"").count(), 1, "INBOX is named once, for the two tools");
    assert_eq!(gmail.matches("http.post_json(").count(), 1);
    let mentions = gmail.matches("NOT_ARCHIVED").count();
    assert_eq!(gmail.matches("NOT_ARCHIVED.contains(").count(), mentions - 1, "the list is only compared");
    let refusal = Regex::new(r"NOT_ARCHIVED\.contains\([^;]*\{\s*return Err\(invalid\(").unwrap();
    assert_eq!(refusal.find_iter(&gmail).count(), 1, "the one use of the list returns the refusal");
}
