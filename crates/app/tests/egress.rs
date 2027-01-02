//! ADR 0002 and ADR 0020: every model call goes through the model gateway adapter, every other call that leaves the
//! machine goes through the OutboundPort to a Connector adapter, which speaks to its own process over stdio, and the
//! calendar adapter reaches its configured host (ADR 0023), and so does the web search adapter its search origin
//! (ADR 0054), and each task Extension its own origin (ADR 0046). The Todoist and Jira Extensions are crates of their own,
//! and so is the client of the MCP servers the user adds, which reaches the origin of each server (ADR 0094). The Gmail Connector is a program
//! of its own that the backend starts; its HTTP module and its IMAP connection are the only places it reaches Google from (ADR 0022,
//! ADR 0089). The
//! backend's HTTP clients are built by the egress module only, over the Egress Allowlist (ADR 0031). Not covered:
//! libraries that open their own connections, and a base URL overridden at start-up.

use std::path::{Path, PathBuf};

use regex::Regex;

// The ways Rust code in this workspace could open an outbound connection.
const OUTBOUND: [&str; 7] =
    ["reqwest", "TcpStream", "UdpSocket", "hyper::client", "ureq", "connect_async", "std::net::TcpStream"];

// The ways it could start a process.
const PROCESS: [&str; 5] =
    ["process::Command", "Command::new", "tokio::process", "program::run", "program::start"];

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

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

fn all_sources() -> Vec<PathBuf> {
    let mut files = Vec::new();
    for krate in std::fs::read_dir(workspace().join("crates")).unwrap() {
        let krate = krate.unwrap().path();
        // The terminal client (ADR 0026) and the stack runner (ADR 0060) are separate programs, not part of the backend.
        if krate.ends_with("tui") || krate.ends_with("stack") || !krate.is_dir() {
            continue;
        }
        sources(&krate.join("src"), &mut files);
    }
    assert!(!files.is_empty());
    files
}

/// The files outside `allowed` that use one of `patterns`.
fn offenders(patterns: &[&str], allowed: &[&str]) -> Vec<String> {
    let root = workspace();
    let allowed: Vec<PathBuf> = allowed.iter().map(|path| root.join(path)).collect();
    let mut found = Vec::new();
    for file in all_sources() {
        if allowed.iter().any(|path| file.starts_with(path)) {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        for pattern in patterns.iter().filter(|pattern| text.contains(*pattern)) {
            found.push(format!("{} uses {pattern}", file.strip_prefix(&root).unwrap().display()));
        }
    }
    found
}

#[test]
fn only_the_egress_module_the_model_gateway_the_calendar_adapter_the_web_search_adapter_the_task_extensions_and_the_gmail_connectors_http_and_imap_modules_open_outbound_connections()
 {
    let found = offenders(
        &OUTBOUND,
        &[
            "crates/adapters/src/outbound/egress.rs",
            "crates/adapters/src/outbound/model",
            "crates/adapters/src/outbound/model.rs",
            "crates/adapters/src/outbound/calendar.rs",
            "crates/adapters/src/outbound/transcription.rs",
            "crates/adapters/src/outbound/connector/web_search.rs",
            "crates/extension-todoist/src/lib.rs",
            "crates/extension-jira/src/lib.rs",
            "crates/feature-mcp/src",
            "crates/connector-gmail/src/http.rs",
            // Ableton Live (ADR 0098): a connection to this machine only, pinned below.
            "crates/adapters/src/outbound/ableton.rs",
            // ADR 0089: Gmail over IMAP; the Connector's own egress test pins where it goes and what it sends.
            "crates/connector-gmail/src/imap_connection.rs",
        ],
    );
    assert!(found.is_empty(), "{found:?}");
}

/// ADR 0098: the link to Live's Remote Script connects to loopback and nowhere else, so nothing leaves the machine
/// through it.
#[test]
fn the_ableton_link_connects_to_loopback_only() {
    let source =
        std::fs::read_to_string(workspace().join("crates/adapters/src/outbound/ableton.rs")).unwrap();
    let connects = Regex::new(r"TcpStream::connect\(([^\n]*)\)\.await").unwrap();
    let targets: Vec<&str> = connects.captures_iter(&source).map(|c| c.get(1).unwrap().as_str()).collect();
    assert_eq!(targets, ["(Ipv4Addr::LOCALHOST, self.setup.port)"]);
    assert!(!source.contains("reqwest") && !source.contains("UdpSocket"));
}

/// ADR 0068, ADR 0092, ADR 0098: the Whisper server and its install, Ableton Live and the download of a chat model are
/// the only programs the backend starts besides a Connector.
#[test]
fn the_only_places_that_start_a_process_are_the_connector_whisper_ableton_live_and_the_model_download() {
    let found = offenders(
        &PROCESS,
        &[
            "crates/adapters/src/outbound/connector/process.rs",
            "crates/adapters/src/outbound/transcription/server.rs",
            "crates/adapters/src/outbound/ableton.rs",
            "crates/adapters/src/outbound/model_download.rs",
            "crates/adapters/src/outbound/model_download",
            "crates/adapters/src/outbound/program.rs",
            // The Things library spawns osascript; it is a local app on this machine, not a network call.
            "crates/things/src/lib.rs",
        ],
    );
    assert!(found.is_empty(), "{found:?}");
}

/// ADR 0031: every HTTP client of the backend is built by the egress module, over the Egress Allowlist, without a
/// proxy from the environment and without following redirects.
#[test]
fn only_the_egress_module_builds_an_http_client() {
    let found = offenders(
        &["ClientBuilder", "Client::builder", "Client::new", "reqwest::get", "redirect::", "proxy("],
        &["crates/adapters/src/outbound/egress.rs", "crates/connector-gmail/src/http.rs"],
    );
    assert!(found.is_empty(), "{found:?}");
    let egress = std::fs::read_to_string(workspace().join("crates/adapters/src/outbound/egress.rs")).unwrap();
    assert!(egress.contains(".no_proxy()") && egress.contains("attempt.stop()"));
}

#[test]
fn the_model_gateway_the_calendar_adapter_and_the_task_extensions_get_their_clients_from_the_egress_allowlist()
 {
    let bare_client = Regex::new(r":\s*(reqwest::)?Client\b").unwrap();
    for file in [
        "crates/adapters/src/outbound/model.rs",
        "crates/adapters/src/outbound/model/endpoint.rs",
        "crates/adapters/src/outbound/calendar.rs",
        "crates/adapters/src/outbound/transcription.rs",
        "crates/adapters/src/outbound/transcription/server.rs",
        "crates/extension-todoist/src/lib.rs",
        "crates/extension-jira/src/lib.rs",
        "crates/feature-mcp/src/client.rs",
    ] {
        let source = std::fs::read_to_string(workspace().join(file)).unwrap();
        assert!(source.contains("Egress::allowing("), "{file}");
        assert!(!bare_client.is_match(&source), "{file} keeps a bare client");
    }
}

/// Calls a Connector: through a binding named like one, through any binding where the `Connector` trait is in scope,
/// or through the trait's method as a path.
fn calls_a_connector(source: &str) -> bool {
    let named = Regex::new(r"connector\w*(\(\))?\s*\.\s*call\s*\(").unwrap();
    let in_scope = Regex::new(r"\bConnector\b").unwrap();
    let method = Regex::new(r"\.\s*call\s*\(").unwrap();
    let path = Regex::new(r"Connector\s*>?\s*::\s*call\b").unwrap();
    named.is_match(source) || path.is_match(source) || (in_scope.is_match(source) && method.is_match(source))
}

#[test]
fn a_call_to_a_connector_from_any_other_place_breaks_that_rule_also_through_another_name_or_the_method_as_a_path()
 {
    let direct = "target.connector.call(tool, &call.arguments)";
    let renamed =
        "use pa_application::port::outbound::Connector;\nlet gmail = &connectors[0];\ngmail.call(tool, args)";
    let path = "connectors.iter().map(|c| Connector::call(c.as_ref(), tool, args))";
    let reference = "let send = <dyn Connector>::call;";
    for violator in [direct, renamed, path, reference] {
        assert!(calls_a_connector(violator), "{violator}");
    }
    assert!(!calls_a_connector("use pa_domain::connector::ConnectorTool;\nclient.call(request)"));
}

#[test]
fn only_the_outbound_port_calls_a_connector_which_is_how_every_call_gets_its_approval_and_disclosure() {
    let root = workspace();
    let allowed = [
        root.join("crates/application/src/service/outbound.rs"),
        // The Mail tab reads for the user, not the model: no Approval or Disclosure (ADR 0034).
        root.join("crates/application/src/service/mail.rs"),
        root.join("crates/application/src/testing.rs"),
        root.join("crates/adapters/src/outbound/connector"),
        // The demo mailbox is a Connector adapter itself; only its own tests call it (ADR 0073).
        root.join("crates/adapters/src/outbound/demo/mail.rs"),
    ];
    let found: Vec<String> = all_sources()
        .into_iter()
        .filter(|file| !allowed.iter().any(|path| file.starts_with(path)))
        .filter(|file| calls_a_connector(&std::fs::read_to_string(file).unwrap()))
        .map(|file| file.strip_prefix(&root).unwrap().display().to_string())
        .collect();
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn the_mail_service_calls_only_the_gmail_lookups_so_the_exemption_from_approval_cannot_cover_a_write() {
    let source = std::fs::read_to_string(workspace().join("crates/application/src/service/mail.rs")).unwrap();
    let tools = Regex::new(r#"lookup\(\s*"([a-z_]+)""#).unwrap();
    let named: Vec<&str> = tools.captures_iter(&source).map(|c| c.get(1).unwrap().as_str()).collect();
    assert!(!named.is_empty());
    for tool in named {
        assert!(["search_messages", "get_message", "list_labels"].contains(&tool), "{tool}");
    }
    assert!(!source.contains("modify_labels"));
}

/// ADR 0066, ADR 0075, ADR 0078: the Mail tab and the Mail Inbox Run write to the mailbox only through the OutboundPort's
/// button act, which writes the Disclosure before the call, and the port sends a button act only for Gmail's
/// archive_message, unarchive_message, label_assistant, report_spam and unreport_spam. The run's one call sits in one
/// place and names only the label tool.
#[test]
fn the_mail_tabs_and_the_runs_only_writes_are_the_button_act_of_the_port_for_exactly_archive_unarchive_the_label_and_report_spam()
 {
    let root = workspace();
    let mut callers: Vec<String> = all_sources()
        .into_iter()
        .filter(|file| std::fs::read_to_string(file).unwrap().contains("send_button_act("))
        .map(|file| file.strip_prefix(&root).unwrap().display().to_string())
        .collect();
    // read_dir order differs per file system.
    callers.sort();
    assert_eq!(
        callers,
        [
            "crates/application/src/service/mail_acts.rs",
            "crates/application/src/service/mail_inbox_run.rs",
            "crates/application/src/service/mail_run_inform.rs",
            "crates/application/src/service/outbound.rs",
            "crates/application/src/service/task_acts.rs"
        ]
    );
    // A Scheduled Task's safe merge (ADR 0104): one call, for the Vault only, so nothing of it leaves the machine.
    let merges = std::fs::read_to_string(root.join("crates/application/src/service/task_acts.rs")).unwrap();
    assert!(!calls_a_connector(&merges), "the merge never calls a Connector itself");
    assert_eq!(merges.matches("send_button_act(").count(), 1);
    assert!(Regex::new(r"send_button_act\(\s*VAULT,").unwrap().is_match(&merges));
    assert!(merges.contains(r#"const VAULT: &str = "vault";"#));
    let acts = std::fs::read_to_string(root.join("crates/application/src/service/mail_acts.rs")).unwrap();
    assert!(!calls_a_connector(&acts), "the acts never call a Connector themselves");
    assert_eq!(acts.matches("send_button_act(").count(), 1);
    let run = std::fs::read_to_string(root.join("crates/application/src/service/mail_inbox_run.rs")).unwrap();
    assert!(!calls_a_connector(&run), "the run never calls a Connector itself");
    assert_eq!(run.matches("send_button_act(").count(), 1);
    assert!(!run.contains("archive_message") && !run.contains("modify_labels"));
    let port = std::fs::read_to_string(root.join("crates/application/src/service/outbound.rs")).unwrap();
    let allowed = Regex::new(r"(?s)const BUTTON_ACTS: \[\(&str, &str\); (\d)\] =\s*\[(.*?)\];").unwrap();
    let found = allowed.captures(&port).expect("the port names its button acts in one list");
    assert_eq!(&found[1], "8");
    let names: Vec<&str> = Regex::new(r#""([a-z_-]+)""#)
        .unwrap()
        .captures_iter(found.get(2).unwrap().as_str())
        .map(|c| c.get(1).unwrap().as_str())
        .collect();
    // The last three are the Vault's, for Inform and its undo (ADR 0081); only the Gmail ones reach Gmail.
    assert_eq!(
        names,
        [
            "gmail",
            "archive_message",
            "gmail",
            "unarchive_message",
            "gmail",
            "label_assistant",
            "gmail",
            "report_spam",
            "gmail",
            "unreport_spam",
            "vault",
            "write",
            "vault",
            "edit",
            "vault",
            "trash"
        ]
    );
    let inform =
        std::fs::read_to_string(root.join("crates/application/src/service/mail_run_inform.rs")).unwrap();
    assert!(!calls_a_connector(&inform), "Inform never calls a Connector itself");
    assert_eq!(inform.matches("send_button_act(").count(), 1);
    assert!(!inform.contains("gmail"), "Inform names no Gmail tool");
    let mail = std::fs::read_to_string(root.join("crates/application/src/service/mail.rs")).unwrap();
    assert!(!mail.contains("archive_message"), "the read-only Mail service names no act");
}

#[test]
fn only_the_connector_adapters_and_the_wiring_name_them_so_the_application_reaches_a_connector_through_its_port()
 {
    let found = offenders(
        &["outbound::connector", "GmailConnector", "ConnectorProcess"],
        &[
            "crates/adapters/src/outbound/connector",
            "crates/adapters/src/outbound/connector.rs",
            // The demo mailbox offers the Gmail adapter's tool list (ADR 0073).
            "crates/adapters/src/outbound/demo/mail.rs",
            "crates/app/src/lib.rs",
        ],
    );
    assert!(found.is_empty(), "{found:?}");
}

/// ADR 0046, ADR 0049: the Todoist Extension sends exactly three things: the read (a POST to the Sync endpoint with
/// `sync_token` and `resource_types`), the read of one task (a GET), and a `commands` field that holds only
/// `item_close`, `item_uncomplete`, `item_update`, `item_add` or `item_delete`. Any other command, or another method,
/// breaks the rule. The fields each command carries are pinned by `todoist_extension.rs`: `item_add` has `content`,
/// `description`, `project_id`, `parent_id` and `due`, and its command a `temp_id`; no `child_order`, priority or label.
#[test]
fn the_todoist_extension_sends_only_the_two_reads_and_the_commands_that_complete_reopen_update_add_or_delete()
{
    let source = std::fs::read_to_string(workspace().join("crates/extension-todoist/src/lib.rs")).unwrap();
    assert!(!source.contains(".put(") && !source.contains(".delete(") && !source.contains(".patch("));
    // The read and the command.
    let calls =
        |verb: &str| Regex::new(&format!(r"\.client\s*\.{verb}\(")).unwrap().find_iter(&source).count();
    assert_eq!((calls("post"), calls("get")), (2, 1));
    assert_eq!(source.matches("append_pair(").count(), 3);
    assert_eq!(source.matches("append_pair(\"commands\"").count(), 1);
    // Every quoted word with an underscore: the two form fields of the read, the five commands and the three argument
    // names a create adds (`temp_id`, `project_id`, `parent_id`), nothing else.
    let words: std::collections::BTreeSet<&str> = Regex::new(r#""([a-z]+_[a-z_]+)""#)
        .unwrap()
        .captures_iter(&source)
        .map(|c| c.get(1).unwrap().as_str())
        .collect();
    assert_eq!(
        words,
        [
            "item_add",
            "item_close",
            "item_delete",
            "item_uncomplete",
            "item_update",
            "parent_id",
            "project_id",
            "resource_types",
            "sync_token",
            "temp_id",
        ]
        .into_iter()
        .collect()
    );
}

/// ADR 0093: the Jira Extension reads the account, the search, one issue, its transitions and the issue types of a
/// project. It writes a transition, a changed issue and a new issue. It has no request that deletes.
#[test]
fn the_jira_extension_sends_only_its_five_reads_and_three_writes_and_never_a_delete() {
    let source = std::fs::read_to_string(workspace().join("crates/extension-jira/src/lib.rs")).unwrap();
    assert!(!source.contains(".delete(") && !source.contains(".patch(") && !source.contains(".request("));
    let calls = |of: &str, verb: &str| source.matches(&format!("{of}.{verb}(")).count();
    assert_eq!((calls("client", "get"), calls("client", "post"), calls("client", "put")), (1, 1, 1));
    assert_eq!((calls("self", "get"), calls("self", "post"), calls("self", "put")), (4, 3, 1));
    let paths: std::collections::BTreeSet<&str> = Regex::new(r#""(/rest/[^"]*)""#)
        .unwrap()
        .captures_iter(&source)
        .map(|c| c.get(1).unwrap().as_str())
        .collect();
    assert_eq!(
        paths,
        [
            "/rest/api/3/issue",
            "/rest/api/3/issue/createmeta/{project}/issuetypes",
            "/rest/api/3/issue/{id}",
            "/rest/api/3/issue/{id}/transitions",
            "/rest/api/3/issue/{id}?fields={}",
            "/rest/api/3/myself",
            "/rest/api/3/search/jql",
        ]
        .into_iter()
        .collect()
    );
}

/// ADR 0047: the Sync reads from an Extension; the one service that does is the Sync service. The Extension is its own
/// port, as the Calendar is, so it does not pass the OutboundPort.
#[test]
fn only_the_sync_service_reads_from_a_task_extension() {
    let root = workspace();
    let allowed = [
        "crates/application/src/port/outbound.rs",
        "crates/application/src/service/sync.rs",
        "crates/application/src/service.rs",
        "crates/application/src/testing.rs",
        "crates/extension-todoist/src",
        "crates/extension-things/src",
        "crates/extension-jira/src",
        // The demo task manager is an Extension in Todoist's place (ADR 0073).
        "crates/adapters/src/outbound/demo/tasks.rs",
        "crates/app/src/extensions.rs",
    ]
    .map(|path| root.join(path));
    let found: Vec<String> = all_sources()
        .into_iter()
        .filter(|file| !allowed.iter().any(|path| file.starts_with(path)))
        .filter(|file| std::fs::read_to_string(file).unwrap().contains("TaskExtension"))
        .map(|file| file.strip_prefix(&root).unwrap().display().to_string())
        .collect();
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn only_the_adapters_crate_and_the_extension_crates_depend_on_an_http_client() {
    let root = workspace();
    for krate in ["domain", "application", "web", "app"] {
        let manifest = std::fs::read_to_string(root.join("crates").join(krate).join("Cargo.toml")).unwrap();
        let dependencies = manifest.split("[dev-dependencies]").next().unwrap();
        assert!(!dependencies.contains("reqwest"), "{krate} depends on reqwest");
    }
}

#[test]
fn the_calendar_address_and_the_gmail_credentials_are_in_no_committed_file() {
    let example = std::fs::read_to_string(workspace().join("config.example.toml")).unwrap();
    assert!(!example.contains("ics_url"));
    assert!(!example.contains("refresh_token"));
    assert!(example.contains("[connectors.gmail]\nenabled = false"));
    assert!(example.contains("[connectors.web_search]\nenabled = false"));
    assert!(example.contains("[connectors.todoist]"));
    assert!(!example.contains("TODOIST_API_TOKEN"));
    assert!(!example.contains("connectors.jira") && !example.contains("PA_JIRA"));
}
