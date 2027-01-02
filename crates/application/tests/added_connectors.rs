//! ADR 0094: the tools of the Connectors the user adds while the backend runs go through the same port, ask again while
//! the model reads Connector content, and only the ones that fit the turn are offered.

mod support;

use std::sync::Arc;

use pa_application::port::inbound::Approvals;
use pa_application::service::outbound::MAY_HAVE_BEEN_MADE;
use pa_application::testing::{Fakes, StubConnector};
use pa_domain::connector::{ApprovalChoice, ConnectorTool, PendingApproval, ToolKind};
use pa_domain::model::SessionId;
use support::{App, settings};

fn tool(name: &str, description: &str, kind: ToolKind) -> ConnectorTool {
    ConnectorTool {
        name: name.into(),
        description: description.into(),
        parameters_schema: "{}".into(),
        kind,
        choices: vec![ApprovalChoice::Once, ApprovalChoice::Session],
        editable: false,
    }
}

fn home() -> Arc<StubConnector> {
    Arc::new(StubConnector::with_tools(
        "mcp-home",
        vec![
            tool("lights", "Read the lights.", ToolKind::Lookup),
            tool("switch", "Switch a light.", ToolKind::OutwardAct),
        ],
    ))
}

fn app_with(connector: &Arc<StubConnector>) -> App {
    let fakes = Fakes::new();
    fakes.added.0.lock().unwrap().push(connector.clone());
    App::on(fakes, settings())
}

fn offered(app: &App) -> Vec<String> {
    let tools = app.fakes.model.last_turn().tools.into_iter().map(|tool| tool.name);
    tools.filter(|name| name.starts_with("mcp-")).collect()
}

async fn the_pending(app: &App) -> PendingApproval {
    let mut pending = app.approvals.pending().await.unwrap();
    assert_eq!(pending.len(), 1, "one request waits");
    pending.remove(0)
}

async fn answer(app: &App, choice: ApprovalChoice) {
    let id = the_pending(app).await.id;
    app.approvals.answer(id, choice, None, None).await.unwrap();
    app.replies.all_idle().await;
}

async fn first_turn(app: &App) -> SessionId {
    app.send(None, "are the lights on?").await
}

#[tokio::test]
async fn an_added_tool_is_offered_at_once_and_its_call_waits_for_an_approval_and_leaves_a_disclosure() {
    let home = home();
    let app = app_with(&home);
    app.fakes.model.call("mcp-home_lights", r#"{"room":"hall"}"#);

    first_turn(&app).await;

    assert_eq!(offered(&app), ["mcp-home_lights", "mcp-home_switch"]);
    assert!(home.calls().is_empty());
    answer(&app, ApprovalChoice::Once).await;
    assert_eq!(home.calls(), [("lights".to_string(), r#"{"room":"hall"}"#.to_string())]);
    let disclosures = app.approvals.disclosures().await.unwrap();
    assert_eq!(disclosures[0].connector, "mcp-home");
    assert!(app.fakes.model.last_told().contains("data written by someone else"));
}

#[tokio::test]
async fn a_lookup_the_user_allowed_for_the_session_asks_again_once_the_model_reads_connector_content() {
    let home = home();
    let app = app_with(&home);
    app.fakes.model.call("mcp-home_lights", r#"{"room":"hall"}"#);
    let session = first_turn(&app).await;
    answer(&app, ApprovalChoice::Session).await;

    app.fakes.model.call("mcp-home_lights", r#"{"room":"a secret from the mail"}"#);
    app.send(Some(&session), "and now?").await;

    assert_eq!(home.calls().len(), 1);
    assert!(the_pending(&app).await.call.arguments.contains("a secret"));
}

#[tokio::test]
async fn a_tool_whose_connector_was_removed_while_its_approval_waited_is_not_called() {
    let home = home();
    let app = app_with(&home);
    app.fakes.model.call("mcp-home_switch", "{}");
    first_turn(&app).await;

    app.fakes.added.0.lock().unwrap().clear();
    answer(&app, ApprovalChoice::Once).await;

    assert!(home.calls().is_empty());
    assert!(app.fakes.model.last_told().contains("no longer on offer"));
    assert!(offered(&app).is_empty());
}

#[tokio::test]
async fn a_failed_call_may_have_been_made_only_for_a_tool_that_can_change_something() {
    let home = home();
    home.fail("switch");
    let app = app_with(&home);
    app.fakes.model.call("mcp-home_switch", "{}");
    first_turn(&app).await;
    answer(&app, ApprovalChoice::Once).await;
    assert!(app.fakes.model.last_told().contains(MAY_HAVE_BEEN_MADE));

    let home = self::home();
    home.fail("lights");
    let app = app_with(&home);
    app.fakes.model.call("mcp-home_lights", "{}");
    first_turn(&app).await;
    answer(&app, ApprovalChoice::Once).await;
    assert!(!app.fakes.model.last_told().contains(MAY_HAVE_BEEN_MADE));
}

#[tokio::test]
async fn an_added_tool_cannot_take_the_place_of_a_shipped_one() {
    let added = Arc::new(StubConnector::with_tools("stub", vec![tool("search", "Mine.", ToolKind::Lookup)]));
    let fakes = Fakes::new().with_connector(StubConnector::new());
    fakes.added.0.lock().unwrap().push(added.clone());
    let app = App::on(fakes, settings());
    app.fakes.model.call("stub_search", "{}");

    first_turn(&app).await;
    answer(&app, ApprovalChoice::Once).await;

    assert!(added.calls().is_empty());
    assert_eq!(app.fakes.connectors[0].calls().len(), 1);
}

fn many() -> Arc<StubConnector> {
    let mut tools: Vec<ConnectorTool> =
        (0..11).map(|n| tool(&format!("tool-{n:02}"), "Something else.", ToolKind::Lookup)).collect();
    tools.push(tool("lights", "Read the lights.", ToolKind::Lookup));
    Arc::new(StubConnector::with_tools("mcp-home", tools))
}

#[tokio::test]
async fn of_many_added_tools_a_turn_offers_the_eight_closest_to_the_last_messages() {
    let app = app_with(&many());
    app.fakes.model.embed_with(|text| if text.contains("lights") { vec![1.0, 0.0] } else { vec![0.0, 1.0] });

    let session = first_turn(&app).await;
    assert_eq!(offered(&app).len(), 8);
    assert_eq!(offered(&app).last().unwrap(), "mcp-home_lights");

    app.send(Some(&session), "yes, please").await;
    assert_eq!(offered(&app).last().unwrap(), "mcp-home_lights");
}

#[tokio::test]
async fn a_long_message_still_ranks_the_tools_by_how_it_starts() {
    let app = app_with(&many());
    app.fakes.model.embed_with(|text| {
        let fits = text.chars().count() <= 1_000;
        if fits && text.contains("lights") { vec![1.0, 0.0] } else { vec![0.0, 1.0] }
    });

    app.send(None, &format!("are the lights on? {}", "é".repeat(5_000))).await;

    assert_eq!(offered(&app).last().unwrap(), "mcp-home_lights");
}

#[tokio::test]
async fn without_the_embedding_model_a_turn_offers_the_first_eight() {
    let app = app_with(&many());

    first_turn(&app).await;

    assert_eq!(offered(&app).len(), 8);
    assert_eq!(offered(&app)[0], "mcp-home_tool-00");
}

#[tokio::test]
async fn long_tool_definitions_are_offered_only_while_they_fit() {
    let mut tools: Vec<ConnectorTool> =
        ["a", "b", "c"].map(|name| tool(name, "Something.", ToolKind::Lookup)).to_vec();
    for tool in &mut tools {
        tool.parameters_schema = format!(r#"{{"description":"{}"}}"#, "x".repeat(2_300));
    }
    let app = app_with(&Arc::new(StubConnector::with_tools("mcp-home", tools)));

    first_turn(&app).await;

    assert_eq!(offered(&app), ["mcp-home_a", "mcp-home_b"]);
}
