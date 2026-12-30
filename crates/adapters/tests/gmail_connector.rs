//! ADR 0022: the backend starts the Connector program and speaks MCP to it over stdio. The real `connector-gmail`
//! binary of this workspace runs against a wiremock Google. Two process faults it cannot be made to show, an
//! inherited environment and a crash, are shown with a stand-in in POSIX shell.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use pa_adapters::outbound::connector::{ConnectorProcess, GmailConnector};
use pa_application::port::outbound::{CONNECTOR_REFUSED, Connector};
use pa_domain::connector::{ApprovalChoice, ToolKind};
use serde_json::{Value, json};
use tempfile::TempDir;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// The Connector program cargo builds in an ancestor of this test's binary: `target/debug/deps/` on older cargo,
/// `target/debug/build/<pkg>/<hash>/out/` since the build-dir layout changed.
fn connector_program() -> PathBuf {
    let here = std::env::current_exe().unwrap();
    here.ancestors()
        .map(|dir| dir.join("connector-gmail"))
        .find(|program| program.is_file())
        .expect("build the Connector first: cargo build --bin connector-gmail")
}

struct Gmail {
    google: MockServer,
    connector: GmailConnector,
}

async fn gmail(timeout: Duration) -> Gmail {
    let google = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({ "access_token": "fake-access-token", "expires_in": 3600, "token_type": "Bearer" }),
        ))
        .mount(&google)
        .await;
    Mock::given(method("GET"))
        .and(path("/gmail/v1/users/me/messages"))
        .and(query_param("q", "slow"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})).set_delay(Duration::from_secs(3)))
        .with_priority(1)
        .mount(&google)
        .await;
    Mock::given(method("GET"))
        .and(path("/gmail/v1/users/me/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "messages": [{ "id": "m-1" }] })))
        .mount(&google)
        .await;
    Mock::given(method("GET"))
        .and(path("/gmail/v1/users/me/messages/m-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "m-1",
            "snippet": "invented invoice INV-0001",
            "payload": { "headers": [
                { "name": "From", "value": "Fake Sender <fake.sender@example.invalid>" },
                { "name": "Subject", "value": "Invoice INV-0001" },
                { "name": "Date", "value": "Mon, 5 Oct 2026 09:00:00 +0000" },
            ] },
        })))
        .mount(&google)
        .await;
    let environment = HashMap::from([
        ("PATH".to_string(), "/usr/bin:/bin".to_string()),
        ("GMAIL_CLIENT_ID".to_string(), "fake-client-id".to_string()),
        ("GMAIL_CLIENT_SECRET".to_string(), "fake-client-secret".to_string()),
        ("GMAIL_REFRESH_TOKEN".to_string(), "fake-refresh-token".to_string()),
        ("GMAIL_API_BASE_URL".to_string(), google.uri()),
        ("GMAIL_OAUTH_BASE_URL".to_string(), google.uri()),
    ]);
    let program = connector_program().to_string_lossy().to_string();
    let connector = GmailConnector::new(ConnectorProcess::new(vec![program], environment, timeout));
    Gmail { google, connector }
}

impl Gmail {
    /// Each start of the Connector refreshes its access token once, so this counts the starts that reached Gmail.
    async fn starts(&self) -> usize {
        let requests = self.google.received_requests().await.unwrap_or_default();
        requests.iter().filter(|r| r.url.path() == "/token").count()
    }
}

struct Stand {
    dir: TempDir,
    connector: GmailConnector,
}

fn stand_in() -> Stand {
    let dir = TempDir::new().unwrap();
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fake-connector.sh");
    let environment = HashMap::from([
        ("PATH".to_string(), "/usr/bin:/bin".to_string()),
        ("FAKE_STARTS".to_string(), dir.path().join("starts").to_string_lossy().to_string()),
    ]);
    let process =
        ConnectorProcess::new(vec!["/bin/sh".into(), script.into()], environment, Duration::from_secs(5));
    Stand { dir, connector: GmailConnector::new(process) }
}

impl Stand {
    fn starts(&self) -> usize {
        std::fs::read_to_string(self.dir.path().join("starts")).map_or(0, |s| s.lines().count())
    }
}

#[tokio::test]
async fn the_connector_offers_three_lookups_and_six_outward_acts_and_modify_labels_without_always() {
    let connector = gmail(Duration::from_secs(5)).await.connector;
    let tools = connector.tools();

    assert_eq!(connector.name(), "gmail");
    let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "search_messages",
            "get_message",
            "list_labels",
            "modify_labels",
            "archive_message",
            "unarchive_message",
            "label_assistant",
            "report_spam",
            "unreport_spam"
        ]
    );
    for lookup in tools.iter().filter(|t| t.kind == ToolKind::Lookup) {
        assert_eq!(lookup.offered(), ApprovalChoice::ALL);
    }
    let modify = tools.iter().find(|t| t.name == "modify_labels").unwrap();
    assert_eq!(modify.kind, ToolKind::OutwardAct);
    assert_eq!(modify.offered(), [ApprovalChoice::Once, ApprovalChoice::Session, ApprovalChoice::Deny]);
}

/// ADR 0066: in a Session the model is offered archive and its undo as Outward Acts with once, Session and deny, never
/// always; "always" is for the button in the Mail tab only.
#[tokio::test]
async fn the_model_is_offered_archive_and_unarchive_as_outward_acts_with_once_session_and_deny() {
    let tools = gmail(Duration::from_secs(5)).await.connector.tools();

    for name in ["archive_message", "unarchive_message", "label_assistant", "report_spam", "unreport_spam"] {
        let tool = tools.iter().find(|t| t.name == name).unwrap();
        assert_eq!(tool.kind, ToolKind::OutwardAct, "{name}");
        assert_eq!(
            tool.offered(),
            [ApprovalChoice::Once, ApprovalChoice::Session, ApprovalChoice::Deny],
            "{name}"
        );
        assert_eq!(
            serde_json::from_str::<Value>(&tool.parameters_schema).unwrap()["required"],
            serde_json::json!(["message_id"])
        );
    }
}

#[tokio::test]
async fn the_tools_offered_to_the_model_are_the_ones_the_connector_program_serves() {
    let gmail = gmail(Duration::from_secs(5)).await;
    let mut client = tokio::process::Command::new(connector_program())
        .env_clear()
        .envs([
            ("GMAIL_CLIENT_ID", "id"),
            ("GMAIL_CLIENT_SECRET", "secret"),
            ("GMAIL_REFRESH_TOKEN", "token"),
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = client.stdin.take().unwrap();
    let requests = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        "\n"
    );
    tokio::io::AsyncWriteExt::write_all(&mut stdin, requests.as_bytes()).await.unwrap();
    drop(stdin);
    let output = client.wait_with_output().await.unwrap();
    let listed: Value =
        serde_json::from_str(String::from_utf8(output.stdout).unwrap().lines().nth(1).unwrap()).unwrap();

    let served = listed["result"]["tools"].as_array().unwrap();
    let offered = gmail.connector.tools();
    assert_eq!(served.len(), offered.len());
    for (served, offered) in served.iter().zip(&offered) {
        assert_eq!(served["name"], offered.name.as_str());
        assert_eq!(served["description"], offered.description.as_str());
        let schema: Value = serde_json::from_str(&offered.parameters_schema).unwrap();
        assert_eq!(served["inputSchema"], schema, "{}", offered.name);
    }
}

#[tokio::test]
async fn a_search_reaches_gmail_through_the_connector_process_and_returns_its_hits() {
    let gmail = gmail(Duration::from_secs(5)).await;

    let answer = gmail.connector.call("search_messages", r#"{"query":"invoice"}"#).await.unwrap();

    let hits: Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(hits[0]["id"], "m-1");
    assert_eq!(hits[0]["subject"], "Invoice INV-0001");
    assert_eq!(gmail.starts().await, 1);
    gmail.connector.call("search_messages", r#"{"query":"again"}"#).await.unwrap();
    assert_eq!(gmail.starts().await, 1);
}

#[tokio::test]
async fn a_tool_error_from_the_connector_is_a_failure_that_carries_no_mail_text() {
    let gmail = gmail(Duration::from_secs(5)).await;

    let failure = gmail.connector.call("get_message", r#"{"id":"m-nope"}"#).await.unwrap_err().to_string();

    assert!(!failure.contains("404") && !failure.contains("m-nope"));
}

/// ADR 0066: a call the Connector refused before any change, or that Gmail answered with a 4xx, changed nothing, and
/// the adapter says so. These are the Connector's real texts, so a rewording on either side fails here. Any other
/// failure, such as a 5xx, may have been made, so it stays an ordinary failure.
#[tokio::test]
async fn a_refusal_of_the_connector_or_of_gmail_says_nothing_was_changed_and_a_server_error_does_not() {
    let gmail = gmail(Duration::from_secs(5)).await;
    Mock::given(method("GET"))
        .and(path("/gmail/v1/users/me/messages/m-trash"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "id": "m-trash", "labelIds": ["TRASH"] })),
        )
        .mount(&gmail.google)
        .await;
    Mock::given(method("GET"))
        .and(path("/gmail/v1/users/me/messages/m-inbox"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "id": "m-inbox", "labelIds": ["INBOX"] })),
        )
        .mount(&gmail.google)
        .await;
    Mock::given(method("POST"))
        .and(path("/gmail/v1/users/me/messages/m-down/modify"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&gmail.google)
        .await;

    let in_trash =
        gmail.connector.call("unarchive_message", r#"{"message_id":"m-trash"}"#).await.unwrap_err();
    let unknown = gmail.connector.call("archive_message", r#"{"message_id":"m-nope"}"#).await.unwrap_err();
    let down = gmail.connector.call("archive_message", r#"{"message_id":"m-down"}"#).await.unwrap_err();

    let not_in_spam = gmail.connector.call("unreport_spam", r#"{"message_id":"m-inbox"}"#).await.unwrap_err();
    let bad_id = gmail.connector.call("archive_message", r#"{"message_id":"../m-1"}"#).await.unwrap_err();
    let other_account =
        gmail.connector.call("archive_message", r#"{"message_id":"mail-work_1-ab"}"#).await.unwrap_err();
    let no_tool = gmail.connector.call("delete_message", r#"{"message_id":"m-1"}"#).await.unwrap_err();
    let no_id = gmail.connector.call("archive_message", "{}").await.unwrap_err();

    assert_eq!(
        [&in_trash, &unknown, &bad_id, &other_account, &no_tool, &not_in_spam].map(|e| e.0.as_str()),
        [CONNECTOR_REFUSED; 6]
    );
    // Not listed as a refusal, so the adapter does not claim that nothing was changed.
    assert_ne!(down.0, CONNECTOR_REFUSED);
    assert_ne!(no_id.0, CONNECTOR_REFUSED);
}

/// The modify POST reaches Gmail but its answer comes after the Connector's request timeout: Gmail may have acted on it.
#[tokio::test]
async fn a_modify_whose_answer_comes_too_late_may_have_been_made() {
    let gmail = gmail(Duration::from_secs(20)).await;
    Mock::given(method("POST"))
        .and(path("/gmail/v1/users/me/messages/m-1/modify"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})).set_delay(Duration::from_secs(8)))
        .expect(1)
        .mount(&gmail.google)
        .await;

    let late = gmail.connector.call("archive_message", r#"{"message_id":"m-1"}"#).await.unwrap_err();

    assert_ne!(late.0, CONNECTOR_REFUSED);
}

#[tokio::test]
async fn arguments_that_are_not_a_json_object_are_refused_before_the_process_is_asked() {
    let gmail = gmail(Duration::from_secs(5)).await;

    assert!(gmail.connector.call("search_messages", "[1]").await.is_err());

    assert!(gmail.google.received_requests().await.unwrap_or_default().is_empty());
}

#[tokio::test]
async fn a_connector_that_does_not_answer_in_time_is_stopped_and_the_next_call_starts_a_fresh_one() {
    let gmail = gmail(Duration::from_secs(1)).await;
    gmail.connector.call("search_messages", r#"{"query":"warm up"}"#).await.unwrap();

    let failure = gmail.connector.call("search_messages", r#"{"query":"slow"}"#).await.unwrap_err();
    assert!(failure.to_string().contains("did not answer in time"));

    assert!(gmail.connector.call("search_messages", r#"{"query":"invoice"}"#).await.is_ok());
    assert_eq!(gmail.starts().await, 2);
}

#[tokio::test]
async fn a_connector_without_its_credentials_fails_the_call_and_does_not_hang() {
    let process = ConnectorProcess::new(
        vec![connector_program().to_string_lossy().to_string()],
        HashMap::new(),
        Duration::from_secs(5),
    );

    assert!(GmailConnector::new(process).call("search_messages", r#"{"query":"x"}"#).await.is_err());
}

#[tokio::test]
async fn a_connector_that_is_not_there_fails_the_call_and_does_not_hang() {
    let process =
        ConnectorProcess::new(vec!["/nonexistent/connector".into()], HashMap::new(), Duration::from_secs(5));
    assert!(GmailConnector::new(process).call("search_messages", "{}").await.is_err());
}

#[tokio::test]
async fn the_process_gets_only_the_environment_it_is_given() {
    let stand = stand_in();
    assert_eq!(stand.connector.call("list_labels", "{}").await.unwrap(), "home=");
}

#[tokio::test]
async fn a_process_that_ended_is_started_again_by_the_next_call() {
    let stand = stand_in();
    stand.connector.call("list_labels", "{}").await.unwrap();

    assert!(stand.connector.call("modify_labels", r#"{"message_id":"m-1"}"#).await.is_err());

    assert!(stand.connector.call("list_labels", "{}").await.is_ok());
    assert_eq!(stand.starts(), 2);
}

/// ADR 0075: a label call that created the label "Assistant" and then got a 4xx from Gmail changed something, so it is
/// not a refusal; the same 4xx with the label already there changed nothing, and is one.
#[tokio::test]
async fn a_label_call_that_created_the_label_before_gmail_refused_the_mail_is_a_failure_and_not_a_refusal() {
    let gmail = gmail(Duration::from_secs(5)).await;
    Mock::given(method("GET"))
        .and(path("/gmail/v1/users/me/labels"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "labels": [] })))
        .up_to_n_times(1)
        .mount(&gmail.google)
        .await;
    Mock::given(method("POST"))
        .and(path("/gmail/v1/users/me/labels"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "id": "Label_1", "name": "Assistant" })),
        )
        .expect(1)
        .mount(&gmail.google)
        .await;
    Mock::given(method("POST"))
        .and(path("/gmail/v1/users/me/messages/m-gone/modify"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&gmail.google)
        .await;
    Mock::given(method("GET"))
        .and(path("/gmail/v1/users/me/labels"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(
                json!({ "labels": [{ "id": "Label_1", "name": "Assistant", "type": "user" }] }),
            ),
        )
        .mount(&gmail.google)
        .await;

    let created_then_refused =
        gmail.connector.call("label_assistant", r#"{"message_id":"m-gone"}"#).await.unwrap_err();
    let refused = gmail.connector.call("label_assistant", r#"{"message_id":"m-gone"}"#).await.unwrap_err();

    assert_ne!(created_then_refused.0, CONNECTOR_REFUSED);
    assert_eq!(refused.0, CONNECTOR_REFUSED);
}
