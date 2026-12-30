//! The Connector binary over MCP against a fake Google: the tool allow-list, the argument checks, and that nothing but
//! labels.list, messages.list, messages.get and the one modify POST reaches Gmail.

mod support;

use std::collections::BTreeSet;
use std::process::Stdio;

use serde_json::{Value, json};
use support::connector::{BINARY, ConnectorProcess};
use support::google::{self, FakeGoogle, HTML_ONLY_TEXT, PLAIN_BODY, text_mail};

async fn started() -> (FakeGoogle, ConnectorProcess) {
    let google = FakeGoogle::start().await;
    let connector = ConnectorProcess::start(&google).await;
    (google, connector)
}

fn strings(value: &Value) -> Vec<String> {
    value.as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect()
}

fn keys(value: &Value) -> BTreeSet<String> {
    value.as_object().unwrap().keys().cloned().collect()
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[tokio::test]
async fn tools_list_is_exactly_the_nine_allow_listed_tools() {
    let (_google, mut connector) = started().await;

    let tools = connector.list_tools().await;

    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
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
    let required =
        |name: &str| tools.iter().find(|t| t["name"] == name).unwrap()["inputSchema"]["required"].clone();
    assert_eq!(required("modify_labels"), json!(["message_id"]));
    assert_eq!(required("search_messages"), json!(["query"]));
    assert_eq!(required("get_message"), json!(["id"]));
    assert_eq!(required("archive_message"), json!(["message_id"]));
    assert_eq!(required("unarchive_message"), json!(["message_id"]));
    assert_eq!(required("label_assistant"), json!(["message_id"]));
    assert_eq!(required("report_spam"), json!(["message_id"]));
    assert_eq!(required("unreport_spam"), json!(["message_id"]));
    connector.close().await;
}

#[tokio::test]
async fn the_tool_list_is_the_one_the_backend_adapter_offers_the_model() {
    let (_google, mut connector) = started().await;

    let tools = connector.list_tools().await;

    let schema = |name: &str| tools.iter().find(|t| t["name"] == name).unwrap()["inputSchema"].clone();
    assert_eq!(
        schema("search_messages")["properties"]["max_results"]["description"],
        "Number of hits, 1 to 25. Default 10."
    );
    assert_eq!(
        schema("modify_labels")["properties"]["add"]["description"],
        "Names of labels to apply, at most 5"
    );
    assert_eq!(schema("list_labels"), json!({ "type": "object", "properties": {} }));
    connector.close().await;
}

#[tokio::test]
async fn search_messages_returns_id_from_subject_date_and_snippet_per_hit() {
    let (google, mut connector) = started().await;

    let hits = connector.call("search_messages", json!({ "query": "invoice newer_than:7d" })).await.json();

    let hits = hits.as_array().unwrap();
    assert_eq!(hits.len(), 2);
    let first = &hits[0];
    assert_eq!(keys(first), set(&["id", "thread_id", "from", "subject", "date", "snippet"]));
    assert_eq!(first["thread_id"], "t-m-plain");
    assert_eq!(first["id"], "m-plain");
    assert_eq!(first["from"], "Fake Sender <fake.sender@example.invalid>");
    assert_eq!(first["subject"], "Invoice INV-0001");
    assert_eq!(first["date"], "Mon, 5 Oct 2026 09:00:00 +0000");
    assert!(first["snippet"].as_str().unwrap().contains("INV-0001"));
    assert_eq!(google.gmail_requests().await[0].query["q"], ["invoice newer_than:7d"]);
    connector.close().await;
}

#[tokio::test]
async fn max_results_limits_the_hits() {
    let (google, mut connector) = started().await;

    let hits = connector.call("search_messages", json!({ "query": "x", "max_results": 1 })).await.json();

    assert_eq!(hits.as_array().unwrap().len(), 1);
    assert_eq!(google.gmail_requests().await[0].query["maxResults"], ["1"]);
    connector.close().await;
}

#[tokio::test]
async fn a_page_token_argument_returns_the_page_with_its_next_token_and_the_next_page_follows() {
    let (google, mut connector) = started().await;

    let first = connector
        .call("search_messages", json!({ "query": "x", "max_results": 1, "page_token": "" }))
        .await
        .json();
    assert_eq!(first["messages"].as_array().unwrap().len(), 1);
    let token = first["next_page_token"].as_str().unwrap().to_string();
    let second = connector
        .call("search_messages", json!({ "query": "x", "max_results": 1, "page_token": token }))
        .await
        .json();
    assert_ne!(second["messages"][0]["id"], first["messages"][0]["id"]);
    let listings: Vec<_> =
        google.gmail_requests().await.into_iter().filter(|r| r.path.ends_with("/messages")).collect();
    assert!(!listings[0].query.contains_key("pageToken"));
    assert_eq!(listings[1].query["pageToken"], [token]);

    let bare = connector.call("search_messages", json!({ "query": "x", "max_results": 1 })).await.json();
    assert!(bare.is_array());
    let bad = connector.call("search_messages", json!({ "query": "x", "page_token": "a b\n" })).await;
    assert!(bad.is_error);
    connector.close().await;
}

#[tokio::test]
async fn get_message_returns_the_headers_and_prefers_the_text_plain_part() {
    let (_google, mut connector) = started().await;

    let message = connector.call("get_message", json!({ "id": "m-plain" })).await.json();

    assert_eq!(message["subject"], "Invoice INV-0001");
    assert_eq!(message["to"], "test.person@example.invalid");
    assert_eq!(message["body"], PLAIN_BODY);
    connector.close().await;
}

#[tokio::test]
async fn get_message_returns_the_thread_id_and_every_authentication_results_header_in_order() {
    let (_google, mut connector) = started().await;

    let message = connector.call("get_message", json!({ "id": "m-plain" })).await.json();
    assert_eq!(message["thread_id"], "t-m-plain");
    assert_eq!(
        message["authentication_results"],
        json!(["mx.google.com; dmarc=pass header.from=example.invalid", "evil.example; dmarc=fail"])
    );

    let html = connector.call("get_message", json!({ "id": "m-html" })).await.json();
    assert_eq!(html["authentication_results"], json!([]));
    connector.close().await;
}

#[tokio::test]
async fn get_message_returns_the_https_unsubscribe_link_and_null_without_the_header() {
    let (_google, mut connector) = started().await;

    let message = connector.call("get_message", json!({ "id": "m-plain" })).await.json();
    assert_eq!(message["unsubscribe_link"], "https://example.invalid/unsubscribe?u=1");

    let html = connector.call("get_message", json!({ "id": "m-html" })).await.json();
    assert_eq!(html["unsubscribe_link"], json!(null));
    connector.close().await;
}

#[tokio::test]
async fn get_message_falls_back_to_stripped_html() {
    let (_google, mut connector) = started().await;

    let message = connector.call("get_message", json!({ "id": "m-html" })).await.json();

    assert_eq!(message["body"], HTML_ONLY_TEXT);
    connector.close().await;
}

#[tokio::test]
async fn a_missing_message_is_reported_as_a_tool_error_without_leaking_anything() {
    let (_google, mut connector) = started().await;

    let result = connector.call("get_message", json!({ "id": "m-nope" })).await;

    assert!(result.is_error);
    assert_eq!(result.text, "Gmail answered HTTP 404");
    connector.close().await;
}

#[tokio::test]
async fn a_message_id_that_is_not_an_id_never_reaches_gmail() {
    let (google, mut connector) = started().await;

    let result = connector.call("get_message", json!({ "id": "../../settings" })).await;

    assert!(result.is_error);
    assert!(google.gmail_requests().await.is_empty());
    connector.close().await;
}

#[tokio::test]
async fn the_token_is_refreshed_once_and_reused_across_calls() {
    let (google, mut connector) = started().await;

    connector.call("search_messages", json!({ "query": "a" })).await;
    connector.call("get_message", json!({ "id": "m-plain" })).await;

    let tokens = google.token_requests().await;
    assert_eq!(tokens.len(), 1);
    let form: Vec<(&str, &str)> = {
        let mut form: Vec<(&str, &str)> =
            tokens[0].form.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        form.sort();
        form
    };
    assert_eq!(
        form,
        [
            ("client_id", "fake-client-id"),
            ("client_secret", "fake-client-secret"),
            ("grant_type", "refresh_token"),
            ("refresh_token", "fake-refresh-token"),
        ]
    );
    let authorizations: BTreeSet<Option<String>> =
        google.gmail_requests().await.into_iter().map(|r| r.authorization).collect();
    assert_eq!(authorizations, BTreeSet::from([Some("Bearer fake-access-token-1".to_string())]));
    connector.close().await;
}

#[tokio::test]
async fn reading_tools_send_only_get_requests_to_gmail() {
    let (google, mut connector) = started().await;

    connector.call("search_messages", json!({ "query": "a" })).await;
    connector.call("get_message", json!({ "id": "m-html" })).await;
    connector.call("list_labels", json!({})).await;

    let methods: BTreeSet<String> = google.gmail_requests().await.into_iter().map(|r| r.method).collect();
    assert_eq!(methods, set(&["GET"]));
    connector.close().await;
}

#[tokio::test]
async fn list_labels_returns_id_name_and_type_per_label() {
    let (_google, mut connector) = started().await;

    let labels = connector.call("list_labels", json!({})).await.json();

    let labels = labels.as_array().unwrap();
    assert_eq!(labels.len(), google::labels().len());
    let paid = labels.iter().find(|l| l["name"] == "Paid").unwrap();
    assert_eq!(paid, &json!({ "id": "Label_1", "name": "Paid", "type": "user" }));
    assert_eq!(keys(&labels[0]), set(&["id", "name", "type"]));
    connector.close().await;
}

#[tokio::test]
async fn modify_labels_adds_and_removes_labels_by_name_with_one_post_to_the_modify_path_of_that_message() {
    let (google, mut connector) = started().await;

    let result = connector
        .call(
            "modify_labels",
            json!({ "message_id": "m-plain", "add": ["Paid", "STARRED"], "remove": ["UNREAD"] }),
        )
        .await
        .json();

    assert_eq!(strings(&result["added"]), ["Paid", "STARRED"]);
    assert_eq!(strings(&result["removed"]), ["UNREAD"]);
    let modify = google.modify_requests().await;
    assert_eq!(modify.len(), 1);
    assert_eq!(modify[0].path, "/gmail/v1/users/me/messages/m-plain/modify");
    assert_eq!(modify[0].authorization.as_deref(), Some("Bearer fake-access-token-1"));
    assert_eq!(google.state().label_ids_of_mail["m-plain"], set(&["INBOX", "Label_1", "STARRED"]));
    connector.close().await;
}

#[tokio::test]
async fn a_label_that_does_not_say_its_type_is_treated_as_a_system_label_so_it_is_refused_unless_it_is_an_allowed_one()
 {
    let google = FakeGoogle::start().await;
    google.state().labels_body = Some(
        r#"{"labels":[{"id":"CATEGORY_PROMOTIONS","name":"CATEGORY_PROMOTIONS"},{"id":"STARRED","name":"STARRED"},{"id":"Label_1","name":"Paid","type":"user"}]}"#.into(),
    );
    let mut connector = ConnectorProcess::start(&google).await;

    let listed = connector.call("list_labels", json!({})).await.json();
    let types: Vec<&str> = listed.as_array().unwrap().iter().map(|l| l["type"].as_str().unwrap()).collect();
    assert_eq!(types, ["system", "system", "user"]);

    let refused = connector
        .call("modify_labels", json!({ "message_id": "m-plain", "add": ["CATEGORY_PROMOTIONS"] }))
        .await;
    assert!(refused.is_error);
    assert_eq!(refused.text, "a label name is a system label this tool does not change");
    assert!(google.modify_requests().await.is_empty());

    let starred =
        connector.call("modify_labels", json!({ "message_id": "m-plain", "add": ["STARRED"] })).await;
    assert!(!starred.is_error);
    connector.close().await;
}

#[tokio::test]
async fn modify_labels_with_only_add_or_only_remove_is_accepted() {
    let (google, mut connector) = started().await;

    let added = connector.call("modify_labels", json!({ "message_id": "m-html", "add": ["Waiting"] })).await;
    let removed =
        connector.call("modify_labels", json!({ "message_id": "m-html", "remove": ["Waiting"] })).await;

    assert!(!added.is_error && !removed.is_error);
    assert_eq!(google.modify_requests().await.len(), 2);
    connector.close().await;
}

#[tokio::test]
async fn a_label_name_that_does_not_exist_is_refused_with_a_fixed_message_and_nothing_is_modified() {
    let (google, mut connector) = started().await;

    let result = connector
        .call("modify_labels", json!({ "message_id": "m-plain", "add": ["Nope-LEAK-MARKER"] }))
        .await;

    assert!(result.is_error);
    assert_eq!(result.text, "a label name is not an existing label");
    assert!(google.modify_requests().await.is_empty());
    connector.close().await;
}

#[tokio::test]
async fn system_labels_other_than_starred_important_and_unread_are_refused_so_archive_and_delete_are_impossible()
 {
    let (google, mut connector) = started().await;

    for name in ["TRASH", "SPAM", "INBOX", "SENT", "DRAFT"] {
        for side in ["add", "remove"] {
            let result = connector
                .call("modify_labels", json!({ "message_id": "m-plain", side: ["Paid", name] }))
                .await;

            assert!(result.is_error);
            assert_eq!(result.text, "a label name is a system label this tool does not change");
        }
    }

    assert!(google.modify_requests().await.is_empty());
    assert_eq!(google.state().label_ids_of_mail["m-plain"], set(&["INBOX", "UNREAD"]));
    connector.close().await;
}

#[tokio::test]
async fn modify_labels_refuses_more_than_5_names_no_names_a_label_on_both_sides_and_a_bad_message_id_before_it_reaches_gmail()
 {
    let (google, mut connector) = started().await;
    let six = json!(["Paid", "Waiting", "STARRED", "IMPORTANT", "UNREAD", "Paid2"]);
    let refusals = [
        (json!({ "message_id": "m-plain", "add": six }), "add and remove take at most 5 label names each"),
        (json!({ "message_id": "m-plain", "remove": six }), "add and remove take at most 5 label names each"),
        (json!({ "message_id": "m-plain" }), "add or remove must name at least one label"),
        (
            json!({ "message_id": "m-plain", "add": ["Paid"], "remove": ["Paid"] }),
            "a label is both added and removed",
        ),
        (json!({ "message_id": "../../settings", "add": ["Paid"] }), "message_id is not a Gmail message id"),
        (json!({ "message_id": "m-plain", "add": "Paid-LEAK-MARKER" }), "add must be a list of strings"),
        (json!({ "message_id": "m-plain", "add": [1] }), "add must be a list of strings"),
    ];

    for (arguments, message) in refusals {
        let result = connector.call("modify_labels", arguments).await;
        assert!(result.is_error);
        assert_eq!(result.text, message);
    }

    assert!(google.modify_requests().await.is_empty());
    connector.close().await;
}

#[tokio::test]
async fn modify_labels_on_a_message_gmail_does_not_know_is_a_tool_error_with_the_status_only() {
    let (_google, mut connector) = started().await;

    let result = connector.call("modify_labels", json!({ "message_id": "m-nope", "add": ["Paid"] })).await;

    assert!(result.is_error);
    assert_eq!(result.text, "Gmail answered HTTP 404");
    connector.close().await;
}

#[tokio::test]
async fn the_only_posts_that_reach_gmail_are_the_modify_path_and_the_creation_of_the_label_assistant() {
    let (google, mut connector) = started().await;

    connector.call("search_messages", json!({ "query": "a" })).await;
    connector.call("list_labels", json!({})).await;
    connector.call("modify_labels", json!({ "message_id": "m-plain", "add": ["Paid"] })).await;
    connector.call("modify_labels", json!({ "message_id": "m-plain/send", "add": ["Paid"] })).await;

    let writes: Vec<(String, String)> = google
        .gmail_requests()
        .await
        .into_iter()
        .filter(|r| r.method != "GET")
        .map(|r| (r.method, r.path))
        .collect();
    assert_eq!(writes, [("POST".to_string(), "/gmail/v1/users/me/messages/m-plain/modify".to_string())]);
    // The one other write is label_assistant's creation of the label "Assistant".
    connector.call("label_assistant", json!({ "message_id": "m-plain" })).await;
    let creations: Vec<String> = google
        .gmail_requests()
        .await
        .into_iter()
        .filter(|r| r.method == "POST" && !r.path.ends_with("/modify"))
        .map(|r| r.path)
        .collect();
    assert_eq!(creations, ["/gmail/v1/users/me/labels"]);
    connector.close().await;
}

#[tokio::test]
async fn a_tool_outside_the_allow_list_is_refused_as_unknown_and_nothing_reaches_gmail() {
    let (google, mut connector) = started().await;

    for name in ["send_message", "delete_message", "create_label"] {
        let refusal = connector.call(name, json!({ "id": "m-plain" })).await;

        assert!(refusal.is_error);
        assert_eq!(refusal.text, format!("Tool {name} not found"));
    }

    assert!(google.requests().await.is_empty());
    connector.close().await;
}

#[tokio::test]
async fn get_message_cuts_a_long_body_at_30000_characters_and_says_so() {
    let google = FakeGoogle::start().await;
    google.state().mails.push(text_mail("m-long", &"a".repeat(40_000)));
    google.state().mails.push(text_mail("m-exact", &"b".repeat(30_000)));
    let mut connector = ConnectorProcess::start(&google).await;

    let long = connector.call("get_message", json!({ "id": "m-long" })).await.json();
    let exact = connector.call("get_message", json!({ "id": "m-exact" })).await.json();

    assert_eq!(long["body"].as_str().unwrap().len(), 30_000);
    assert_eq!(long["truncated"], true);
    assert_eq!(exact["body"].as_str().unwrap().len(), 30_000);
    assert!(exact.get("truncated").is_none());
    connector.close().await;
}

#[tokio::test]
async fn max_results_is_clamped_to_1_to_25_and_a_value_that_is_not_an_integer_is_a_fixed_error() {
    let (google, mut connector) = started().await;

    for max in [0, -5, 100] {
        connector.call("search_messages", json!({ "query": "x", "max_results": max })).await;
    }
    let sizes: Vec<Vec<String>> = google
        .gmail_requests()
        .await
        .into_iter()
        .filter(|r| r.path.ends_with("/messages"))
        .map(|r| r.query["maxResults"].clone())
        .collect();
    assert_eq!(sizes, [["1"], ["1"], ["25"]]);

    let bad =
        connector.call("search_messages", json!({ "query": "x", "max_results": "abc-LEAK-MARKER" })).await;
    assert!(bad.is_error);
    assert_eq!(bad.text, "max_results must be an integer");
    connector.close().await;
}

#[tokio::test]
async fn a_blank_or_over_long_query_is_refused_before_it_reaches_gmail() {
    let (google, mut connector) = started().await;

    let blank = connector.call("search_messages", json!({ "query": "   " })).await;
    let long = connector.call("search_messages", json!({ "query": "q".repeat(501) })).await;
    let at_limit = connector.call("search_messages", json!({ "query": "q".repeat(500) })).await;

    assert_eq!(blank.text, "query must not be blank");
    assert_eq!(long.text, "query must be at most 500 characters");
    assert!(!at_limit.is_error);
    let listings =
        google.gmail_requests().await.into_iter().filter(|r| r.path.ends_with("/messages")).count();
    assert_eq!(listings, 1);
    connector.close().await;
}

#[tokio::test]
async fn a_malformed_gmail_answer_gives_a_fixed_error_that_does_not_quote_the_answer() {
    let (google, mut connector) = started().await;

    google.state().listing_body = Some(r#"{"messages": LEAK-MARKER-listing"#.into());
    let search = connector.call("search_messages", json!({ "query": "x" })).await;
    google.state().message_body = Some(r#"{"payload": LEAK-MARKER-message"#.into());
    let get = connector.call("get_message", json!({ "id": "m-plain" })).await;

    for result in [search, get] {
        assert!(result.is_error);
        assert_eq!(result.text, "Gmail or the token endpoint sent something this connector could not use");
    }
    connector.close().await;
}

#[tokio::test]
async fn a_listed_id_that_is_not_a_message_id_is_skipped() {
    let google = FakeGoogle::start().await;
    google.state().listing_body = Some(r#"{"messages":[{"id":"../../x"},{"id":"m-plain"}]}"#.into());
    let mut connector = ConnectorProcess::start(&google).await;

    let hits = connector.call("search_messages", json!({ "query": "x" })).await.json();

    let ids: Vec<&str> = hits.as_array().unwrap().iter().map(|h| h["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["m-plain"]);
    connector.close().await;
}

#[tokio::test]
async fn a_failed_token_refresh_is_a_tool_error_that_does_not_echo_the_token() {
    let google = FakeGoogle::start().await;
    google.state().refresh_token = "some-other-token".into();
    let mut connector = ConnectorProcess::start(&google).await;

    let result = connector.call("search_messages", json!({ "query": "a" })).await;

    assert!(result.is_error);
    assert!(!result.text.contains("fake-refresh-token"));
    connector.close().await;
}

#[tokio::test]
async fn gmail_that_cannot_be_reached_is_a_fixed_error() {
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut connector = ConnectorProcess::start_at(&format!("http://127.0.0.1:{closed}")).await;

    let result = connector.call("search_messages", json!({ "query": "a" })).await;

    assert!(result.is_error);
    assert_eq!(result.text, "could not reach Gmail or the token endpoint");
    connector.close().await;
}

#[tokio::test]
async fn tool_calls_are_logged_by_name_outcome_and_duration_only() {
    let (_google, mut connector) = started().await;

    connector.call("search_messages", json!({ "query": "invoice newer_than:7d" })).await;
    connector.call("modify_labels", json!({ "message_id": "m-plain", "add": ["Nope-LEAK-MARKER"] })).await;

    let stderr = connector.close().await;
    let lines: Vec<&str> = stderr.lines().map(|l| l.split(" ms=").next().unwrap()).collect();
    assert_eq!(lines, ["tool=search_messages ok=true", "tool=modify_labels ok=false"]);
}

#[test]
fn the_process_exits_when_credentials_are_missing_naming_the_variables() {
    let output = std::process::Command::new(BINARY).env_clear().stdin(Stdio::null()).output().unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("GMAIL_CLIENT_ID, GMAIL_CLIENT_SECRET, GMAIL_REFRESH_TOKEN")
    );
}

#[test]
fn the_process_exits_on_a_base_url_that_is_not_https_without_repeating_it() {
    let output = std::process::Command::new(BINARY)
        .env_clear()
        .env("GMAIL_CLIENT_ID", "id")
        .env("GMAIL_CLIENT_SECRET", "secret")
        .env("GMAIL_REFRESH_TOKEN", "token")
        .env("GMAIL_API_BASE_URL", "http://secret-host.invalid")
        .stdin(Stdio::null())
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("GMAIL_API_BASE_URL") && !stderr.contains("secret-host"));
}

#[tokio::test]
async fn get_message_says_whether_the_mail_is_in_the_inbox() {
    let (google, mut connector) = started().await;
    google.state().label_ids_of_mail.insert("m-html".into(), set(&["Label_1"]));

    let inbox = connector.call("get_message", json!({ "id": "m-plain" })).await.json();
    let archived = connector.call("get_message", json!({ "id": "m-html" })).await.json();

    assert_eq!((inbox["in_inbox"].as_bool(), archived["in_inbox"].as_bool()), (Some(true), Some(false)));
    assert_eq!((inbox["archived"].as_bool(), archived["archived"].as_bool()), (Some(false), Some(true)));
    for label in ["TRASH", "SPAM", "DRAFT"] {
        google.state().label_ids_of_mail.insert("m-html".into(), set(&[label]));
        let elsewhere = connector.call("get_message", json!({ "id": "m-html" })).await.json();
        assert_eq!(
            (elsewhere["in_inbox"].as_bool(), elsewhere["archived"].as_bool()),
            (Some(false), Some(false))
        );
    }
    google.state().label_ids_of_mail.insert("m-html".into(), set(&["SENT"]));
    let sent = connector.call("get_message", json!({ "id": "m-html" })).await.json();
    assert_eq!((sent["in_inbox"].as_bool(), sent["archived"].as_bool()), (Some(false), Some(true)));
    connector.close().await;
}

/// ADR 0066, decisions #30 and #33: Move to inbox is for archived mail only. A mail in Trash, Spam or Drafts is
/// refused after the one read of its labels, and no POST reaches Gmail.
#[tokio::test]
async fn unarchive_message_refuses_a_mail_in_trash_spam_or_drafts_before_any_post() {
    let (google, mut connector) = started().await;

    for label in ["TRASH", "SPAM", "DRAFT"] {
        google.state().label_ids_of_mail.insert("m-html".into(), set(&[label, "Label_1"]));

        let result = connector.call("unarchive_message", json!({ "message_id": "m-html" })).await;

        assert!(result.is_error, "{label}");
        assert_eq!(result.text, "the mail is in Trash, Spam or Drafts, not archived", "{label}");
        assert_eq!(google.state().label_ids_of_mail["m-html"], set(&[label, "Label_1"]));
    }
    assert!(google.modify_requests().await.is_empty());
    connector.close().await;
}

/// ADR 0066, decision #33: a mail you sent to yourself has INBOX and SENT. Archive and its Undo both go through.
#[tokio::test]
async fn a_mail_sent_to_yourself_is_archived_and_put_back_with_undo() {
    let (google, mut connector) = started().await;
    google.state().label_ids_of_mail.insert("m-html".into(), set(&["INBOX", "SENT"]));

    let archived = connector.call("archive_message", json!({ "message_id": "m-html" })).await;
    assert!(!archived.is_error, "{}", archived.text);
    assert_eq!(google.state().label_ids_of_mail["m-html"], set(&["SENT"]));
    let undone = connector.call("unarchive_message", json!({ "message_id": "m-html" })).await;

    assert!(!undone.is_error, "{}", undone.text);
    assert_eq!(google.state().label_ids_of_mail["m-html"], set(&["INBOX", "SENT"]));
    assert_eq!(google.modify_requests().await.len(), 2);
    connector.close().await;
}

#[tokio::test]
async fn archive_message_removes_inbox_only_with_one_post_to_the_modify_path_and_ignores_any_other_argument()
{
    let (google, mut connector) = started().await;

    let result = connector
        .call(
            "archive_message",
            json!({ "message_id": "m-plain", "add": ["TRASH"], "remove": ["UNREAD"], "label": "SPAM" }),
        )
        .await;

    assert!(!result.is_error, "{}", result.text);
    assert_eq!(result.json(), json!({ "id": "m-plain", "in_inbox": false }));
    let modify = google.modify_requests().await;
    assert_eq!(modify.len(), 1);
    assert_eq!(modify[0].path, "/gmail/v1/users/me/messages/m-plain/modify");
    let body: Value = serde_json::from_str(&modify[0].body).unwrap();
    assert_eq!(body, json!({ "addLabelIds": [], "removeLabelIds": ["INBOX"] }));
    assert_eq!(google.state().label_ids_of_mail["m-plain"], set(&["UNREAD"]));
    connector.close().await;
}

#[tokio::test]
async fn unarchive_message_adds_inbox_only_with_one_post_to_the_modify_path() {
    let (google, mut connector) = started().await;
    google.state().label_ids_of_mail.insert("m-html".into(), set(&["Label_1"]));

    let result =
        connector.call("unarchive_message", json!({ "message_id": "m-html", "add": ["SENT"] })).await;

    assert!(!result.is_error, "{}", result.text);
    assert_eq!(result.json(), json!({ "id": "m-html", "in_inbox": true }));
    let modify = google.modify_requests().await;
    assert_eq!(modify.len(), 1);
    let body: Value = serde_json::from_str(&modify[0].body).unwrap();
    assert_eq!(body, json!({ "addLabelIds": ["INBOX"], "removeLabelIds": [] }));
    assert_eq!(google.state().label_ids_of_mail["m-html"], set(&["INBOX", "Label_1"]));
    connector.close().await;
}

#[tokio::test]
async fn archive_and_unarchive_refuse_a_message_id_that_is_not_an_id_before_any_request() {
    let (google, mut connector) = started().await;

    for tool in ["archive_message", "unarchive_message"] {
        for arguments in [
            json!({ "message_id": "../../settings" }),
            json!({ "message_id": "m-plain/send" }),
            json!({ "message_id": 7 }),
            json!({ "id": "m-plain" }),
        ] {
            let result = connector.call(tool, arguments).await;
            assert!(result.is_error, "{tool}");
        }
    }

    assert!(google.requests().await.is_empty());
    connector.close().await;
}

#[tokio::test]
async fn archive_message_on_a_message_gmail_does_not_know_is_a_tool_error_with_the_status_only() {
    let (_google, mut connector) = started().await;

    let result = connector.call("archive_message", json!({ "message_id": "m-nope" })).await;

    assert!(result.is_error);
    assert_eq!(result.text, "Gmail answered HTTP 404");
    connector.close().await;
}

#[tokio::test]
async fn label_assistant_creates_the_label_once_and_applies_it_with_one_post_to_the_modify_path() {
    let (google, mut connector) = started().await;

    let first = connector.call("label_assistant", json!({ "message_id": "m-plain" })).await;
    let second = connector.call("label_assistant", json!({ "message_id": "m-html" })).await;

    assert!(!first.is_error && !second.is_error, "{} {}", first.text, second.text);
    assert_eq!(first.json(), json!({ "id": "m-plain", "added": ["Assistant"], "removed": [] }));
    let created = google.label_creations().await;
    assert_eq!(created.len(), 1, "the second mail finds the label");
    assert_eq!(serde_json::from_str::<Value>(&created[0].body).unwrap()["name"], "Assistant");
    let applied = google.modify_requests().await;
    assert_eq!(applied.len(), 2);
    assert_eq!(applied[0].path, "/gmail/v1/users/me/messages/m-plain/modify");
    let body: Value = serde_json::from_str(&applied[0].body).unwrap();
    assert_eq!(body, json!({ "addLabelIds": ["Label_11"], "removeLabelIds": [] }));
    assert_eq!(google.state().label_ids_of_mail["m-plain"], set(&["INBOX", "UNREAD", "Label_11"]));
    connector.close().await;
}

#[tokio::test]
async fn label_assistant_uses_a_label_the_user_already_has_and_creates_nothing() {
    let (google, mut connector) = started().await;
    google.state().labels.push(google::LabelDef {
        id: "Label_9".into(),
        name: "Assistant".into(),
        kind: "user".into(),
    });

    let result = connector.call("label_assistant", json!({ "message_id": "m-plain" })).await;

    assert!(!result.is_error, "{}", result.text);
    assert!(google.label_creations().await.is_empty());
    assert_eq!(google.state().label_ids_of_mail["m-plain"], set(&["INBOX", "UNREAD", "Label_9"]));
    connector.close().await;
}

#[tokio::test]
async fn label_assistant_takes_no_label_name_so_every_other_name_is_refused() {
    let (google, mut connector) = started().await;

    let result = connector
        .call(
            "label_assistant",
            json!({ "message_id": "m-plain", "name": "Paid", "label": "STARRED", "add": ["TRASH"], "remove": ["INBOX"] }),
        )
        .await;

    assert!(!result.is_error, "{}", result.text);
    let created = google.label_creations().await;
    assert_eq!(serde_json::from_str::<Value>(&created[0].body).unwrap()["name"], "Assistant");
    let body: Value = serde_json::from_str(&google.modify_requests().await[0].body).unwrap();
    assert_eq!(body["removeLabelIds"], json!([]));
    assert_eq!(body["addLabelIds"].as_array().unwrap().len(), 1);
    assert_eq!(google.state().label_ids_of_mail["m-plain"], set(&["INBOX", "UNREAD", "Label_11"]));
    connector.close().await;
}

#[tokio::test]
async fn label_assistant_refuses_a_message_id_that_is_not_an_id_before_any_request() {
    let (google, mut connector) = started().await;

    for arguments in [json!({ "message_id": "../../settings" }), json!({ "message_id": 7 }), json!({})] {
        assert!(connector.call("label_assistant", arguments).await.is_error);
    }

    assert!(google.requests().await.is_empty());
    connector.close().await;
}

#[tokio::test]
async fn label_assistant_on_a_message_gmail_does_not_know_is_a_tool_error_with_the_status_only() {
    let (google, mut connector) = started().await;
    google.state().labels.push(google::LabelDef {
        id: "Label_9".into(),
        name: "Assistant".into(),
        kind: "user".into(),
    });

    let result = connector.call("label_assistant", json!({ "message_id": "m-nope" })).await;

    assert!(result.is_error);
    assert_eq!(result.text, "Gmail answered HTTP 404");
    connector.close().await;
}

#[tokio::test]
async fn label_assistant_finds_the_label_without_regard_to_case_and_creates_nothing() {
    let (google, mut connector) = started().await;
    google.state().labels.push(google::LabelDef {
        id: "Label_9".into(),
        name: "assistant".into(),
        kind: "user".into(),
    });

    let result = connector.call("label_assistant", json!({ "message_id": "m-plain" })).await;

    assert!(!result.is_error, "{}", result.text);
    assert!(google.label_creations().await.is_empty());
    assert_eq!(google.state().label_ids_of_mail["m-plain"], set(&["INBOX", "UNREAD", "Label_9"]));
    connector.close().await;
}

#[tokio::test]
async fn label_assistant_looks_the_label_up_for_each_mail_and_makes_it_again_when_it_is_gone() {
    let (google, mut connector) = started().await;

    for id in ["m-plain", "m-html", "m-plain"] {
        assert!(!connector.call("label_assistant", json!({ "message_id": id })).await.is_error);
    }

    let lookups = |requests: &[google::Request]| {
        requests.iter().filter(|r| r.method == "GET" && r.path == "/gmail/v1/users/me/labels").count()
    };
    assert_eq!(lookups(&google.gmail_requests().await), 3, "one lookup for each mail");
    assert_eq!(google.label_creations().await.len(), 1);

    // The user deletes the label: the next mail finds it gone, and the label is created again.
    google.state().labels.retain(|l| l.name != "Assistant");
    assert!(!connector.call("label_assistant", json!({ "message_id": "m-html" })).await.is_error);
    assert_eq!(google.label_creations().await.len(), 2);
    assert_eq!(lookups(&google.gmail_requests().await), 4);
    connector.close().await;
}

#[tokio::test]
async fn a_mail_gmail_refuses_after_the_label_was_created_is_not_reported_as_a_refusal_that_changed_nothing()
{
    let (google, mut connector) = started().await;

    let first = connector.call("label_assistant", json!({ "message_id": "m-nope" })).await;

    assert!(first.is_error);
    assert_eq!(google.label_creations().await.len(), 1, "the label was created");
    assert!(!first.text.starts_with("Gmail answered HTTP 4"), "{}", first.text);
    // The label exists now, so a refusal of a later mail changed nothing and says so.
    let later = connector.call("label_assistant", json!({ "message_id": "m-nope" })).await;
    assert_eq!(later.text, "Gmail answered HTTP 404");
    connector.close().await;
}

#[tokio::test]
async fn a_label_renamed_between_two_calls_is_not_written_by_the_second() {
    let (google, mut connector) = started().await;
    assert!(!connector.call("label_assistant", json!({ "message_id": "m-plain" })).await.is_error);
    let renamed = {
        let mut state = google.state();
        let label = state.labels.iter_mut().find(|l| l.name == "Assistant").unwrap();
        label.name = "Receipts".into();
        label.id.clone()
    };

    let result = connector.call("label_assistant", json!({ "message_id": "m-html" })).await;

    assert!(!result.is_error, "{}", result.text);
    assert_eq!(google.label_creations().await.len(), 2);
    let labels = google.state().label_ids_of_mail["m-html"].clone();
    assert!(!labels.contains(&renamed), "{labels:?}");
    assert_eq!(labels.len(), 2, "INBOX and the new label");
    connector.close().await;
}

/// ADR 0078: report_spam adds SPAM and removes INBOX with one POST, reads nothing first, and ignores any other argument.
#[tokio::test]
async fn report_spam_moves_the_mail_to_spam_with_one_post_and_no_read() {
    let (google, mut connector) = started().await;

    let result = connector
        .call("report_spam", json!({ "message_id": "m-plain", "add": ["TRASH"], "remove": ["UNREAD"] }))
        .await;

    assert!(!result.is_error, "{}", result.text);
    assert_eq!(result.json(), json!({ "id": "m-plain", "in_spam": true }));
    let requests = google.gmail_requests().await;
    assert_eq!(requests.len(), 1, "no read first");
    let modify = google.modify_requests().await;
    assert_eq!(modify[0].path, "/gmail/v1/users/me/messages/m-plain/modify");
    let body: Value = serde_json::from_str(&modify[0].body).unwrap();
    assert_eq!(body, json!({ "addLabelIds": ["SPAM"], "removeLabelIds": ["INBOX"] }));
    assert_eq!(google.state().label_ids_of_mail["m-plain"], set(&["SPAM", "UNREAD"]));
    connector.close().await;
}

#[tokio::test]
async fn report_spam_and_unreport_spam_refuse_a_message_id_that_is_not_an_id_before_any_request() {
    let (google, mut connector) = started().await;

    for tool in ["report_spam", "unreport_spam"] {
        for arguments in [
            json!({ "message_id": "../../settings" }),
            json!({ "message_id": "m-plain/send" }),
            json!({ "message_id": 7 }),
            json!({ "id": "m-plain" }),
        ] {
            assert!(connector.call(tool, arguments).await.is_error, "{tool}");
        }
    }

    assert!(google.requests().await.is_empty());
    connector.close().await;
}

#[tokio::test]
async fn unreport_spam_moves_a_mail_in_spam_back_to_the_inbox_with_one_post() {
    let (google, mut connector) = started().await;
    google.state().label_ids_of_mail.insert("m-html".into(), set(&["SPAM", "Label_1"]));

    let result = connector.call("unreport_spam", json!({ "message_id": "m-html" })).await;

    assert!(!result.is_error, "{}", result.text);
    assert_eq!(result.json(), json!({ "id": "m-html", "in_spam": false }));
    let modify = google.modify_requests().await;
    assert_eq!(modify.len(), 1);
    let body: Value = serde_json::from_str(&modify[0].body).unwrap();
    assert_eq!(body, json!({ "addLabelIds": ["INBOX"], "removeLabelIds": ["SPAM"] }));
    assert_eq!(google.state().label_ids_of_mail["m-html"], set(&["INBOX", "Label_1"]));
    connector.close().await;
}

#[tokio::test]
async fn unreport_spam_refuses_a_mail_without_spam_before_any_post() {
    let (google, mut connector) = started().await;

    let result = connector.call("unreport_spam", json!({ "message_id": "m-plain" })).await;

    assert!(result.is_error);
    assert_eq!(result.text, "the mail is not in Spam");
    assert!(google.modify_requests().await.is_empty());
    connector.close().await;
}

#[tokio::test]
async fn modify_labels_still_refuses_spam_and_get_message_says_whether_the_mail_is_in_spam() {
    let (google, mut connector) = started().await;

    let refused = connector.call("modify_labels", json!({ "message_id": "m-plain", "add": ["SPAM"] })).await;
    assert!(refused.is_error);
    assert!(google.modify_requests().await.is_empty());
    let inbox = connector.call("get_message", json!({ "id": "m-plain" })).await.json();
    google.state().label_ids_of_mail.insert("m-html".into(), set(&["SPAM"]));
    let spam = connector.call("get_message", json!({ "id": "m-html" })).await.json();

    assert_eq!((inbox["in_spam"].as_bool(), spam["in_spam"].as_bool()), (Some(false), Some(true)));
    connector.close().await;
}

/// An id of another mail account (`mail-<name>_...`) reads as a Gmail id in every other way, so it could go to Google.
#[tokio::test]
async fn an_id_of_another_mail_account_is_refused_by_every_tool_before_any_request() {
    let (google, mut connector) = started().await;
    let id = "mail-work_6723-00000000000000000000000000000000";
    let read = connector.call("get_message", json!({ "id": id })).await;
    assert_eq!((read.is_error, read.text.as_str()), (true, "id is not a Gmail message id"));
    for tool in [
        "modify_labels",
        "archive_message",
        "unarchive_message",
        "label_assistant",
        "report_spam",
        "unreport_spam",
    ] {
        let refused = connector.call(tool, json!({ "message_id": id, "add": ["Paid"] })).await;
        assert_eq!(refused.text, "message_id is not a Gmail message id", "{tool}");
    }
    assert!(google.requests().await.is_empty());
}
