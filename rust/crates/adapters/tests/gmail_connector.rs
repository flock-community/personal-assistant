//! ADR 0022: the backend starts the Connector program and speaks MCP to it over stdio. A shell script stands in for
//! the Gmail Connector.

use std::collections::HashMap;
use std::time::Duration;

use pa_adapters::outbound::connector::{ConnectorProcess, GmailConnector};
use pa_application::port::outbound::Connector;
use pa_domain::connector::{ApprovalChoice, ToolKind};
use tempfile::TempDir;

struct Fake {
    dir: TempDir,
    connector: GmailConnector,
}

fn fake(timeout: Duration) -> Fake {
    let dir = TempDir::new().unwrap();
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fake-connector.sh");
    let environment = HashMap::from([
        ("PATH".to_string(), "/usr/bin:/bin".to_string()),
        ("GMAIL_CLIENT_ID".to_string(), "fake-client-id".to_string()),
        ("FAKE_STARTS".to_string(), dir.path().join("starts").to_string_lossy().to_string()),
    ]);
    let process = ConnectorProcess::new(vec!["/bin/sh".into(), script.into()], environment, timeout);
    Fake { dir, connector: GmailConnector::new(process) }
}

impl Fake {
    fn starts(&self) -> usize {
        std::fs::read_to_string(self.dir.path().join("starts")).map_or(0, |s| s.lines().count())
    }
}

#[test]
fn the_connector_offers_three_lookups_and_modify_labels_as_the_one_outward_act_without_always() {
    let connector = fake(Duration::from_secs(5)).connector;
    let tools = connector.tools();

    assert_eq!(connector.name(), "gmail");
    let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["search_messages", "get_message", "list_labels", "modify_labels"]);
    for lookup in tools.iter().filter(|t| t.kind == ToolKind::Lookup) {
        assert_eq!(lookup.offered(), ApprovalChoice::ALL);
    }
    let modify = tools.iter().find(|t| t.name == "modify_labels").unwrap();
    assert_eq!(modify.kind, ToolKind::OutwardAct);
    assert_eq!(modify.offered(), [ApprovalChoice::Once, ApprovalChoice::Session, ApprovalChoice::Deny]);
}

#[tokio::test]
async fn a_search_reaches_the_process_over_mcp_and_returns_its_text() {
    let fake = fake(Duration::from_secs(5));

    let answer = fake.connector.call("search_messages", r#"{"query":"invoice"}"#).await.unwrap();

    assert_eq!(answer, "INV-0001 from fake-client-id");
    assert_eq!(fake.starts(), 1);
    fake.connector.call("search_messages", r#"{"query":"again"}"#).await.unwrap();
    assert_eq!(fake.starts(), 1);
}

#[tokio::test]
async fn the_process_gets_only_the_environment_it_is_given() {
    let fake = fake(Duration::from_secs(5));
    assert_eq!(fake.connector.call("list_labels", "{}").await.unwrap(), "home=");
}

#[tokio::test]
async fn a_tool_error_from_the_connector_is_a_failure_that_carries_no_mail_text() {
    let fake = fake(Duration::from_secs(5));

    let failure = fake.connector.call("get_message", r#"{"id":"m-nope"}"#).await.unwrap_err().to_string();

    assert!(!failure.contains("404") && !failure.contains("m-nope"));
}

#[tokio::test]
async fn arguments_that_are_not_a_json_object_are_refused_before_the_process_is_asked() {
    let fake = fake(Duration::from_secs(5));
    assert!(fake.connector.call("search_messages", "[1]").await.is_err());
    assert_eq!(fake.starts(), 0);
}

#[tokio::test]
async fn a_process_that_ended_is_started_again_by_the_next_call() {
    let fake = fake(Duration::from_secs(5));
    fake.connector.call("search_messages", r#"{"query":"invoice"}"#).await.unwrap();

    assert!(fake.connector.call("modify_labels", r#"{"message_id":"m-1"}"#).await.is_err());

    assert!(
        fake.connector.call("search_messages", r#"{"query":"invoice"}"#).await.unwrap().contains("INV-0001")
    );
    assert_eq!(fake.starts(), 2);
}

#[tokio::test]
async fn a_connector_that_does_not_answer_in_time_is_stopped_and_the_next_call_starts_a_fresh_one() {
    let fake = fake(Duration::from_secs(1));
    fake.connector.call("search_messages", r#"{"query":"warm up"}"#).await.unwrap();

    let failure = fake.connector.call("search_messages", r#"{"query":"slow"}"#).await.unwrap_err();
    assert!(failure.to_string().contains("did not answer in time"));

    assert!(fake.connector.call("search_messages", r#"{"query":"invoice"}"#).await.is_ok());
    assert_eq!(fake.starts(), 2);
}

#[tokio::test]
async fn a_connector_that_is_not_there_fails_the_call_and_does_not_hang() {
    let process =
        ConnectorProcess::new(vec!["/nonexistent/connector".into()], HashMap::new(), Duration::from_secs(5));
    assert!(GmailConnector::new(process).call("search_messages", "{}").await.is_err());
}
