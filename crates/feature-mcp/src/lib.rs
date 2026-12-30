//! MCP servers the user adds, as a Feature (ADR 0094): the servers with their addresses, tokens and tools, kept in the
//! Feature's own storage, and the Connector the OutboundPort calls for each. The model reaches none of the controls.

mod client;
mod server;

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use pa_application::feature::{
    Action, ActionPlace, Applies, Feature, FeatureDescription, FeatureDetail, FeatureGroup, FeatureState,
    Field, FieldInput, FieldKind, FieldOption, Media, Outcome, Reach, Refusal, SecretSource, Stage,
};
use pa_application::port::outbound::{
    AddedConnectors, ApprovalStore, BlockedCallLog, Connector, ExtensionStorage, StoreError,
};
use serde::{Deserialize, Serialize};

use client::McpError;
use server::{Record, Server, Use, checked_name, checked_url};

/// Whose storage holds the servers, and the Feature's id.
pub const ID: &str = "mcp-servers";

const STATE: &str = "state";

const UNREADABLE: &str = "The stored MCP servers cannot be read, so none is in use. Start again under Privacy, or go back to the version that stored them.";

const ADD: &str = "Add a server";
const NAME: &str = "name";
const URL: &str = "url";
const TOKEN: &str = "token";

/// What is stored, as one JSON value.
#[derive(Default, Serialize, Deserialize)]
struct Stored {
    on: bool,
    confirmed: bool,
    servers: Vec<Record>,
}

#[derive(Clone, Default)]
struct State {
    on: bool,
    confirmed: bool,
    servers: Vec<Arc<Server>>,
    /// The stored value cannot be read, so nothing is written over it until the user starts again.
    unreadable: bool,
}

pub struct McpServers {
    description: FeatureDescription,
    storage: ExtensionStorage,
    approvals: Arc<dyn ApprovalStore>,
    blocked: Arc<dyn BlockedCallLog>,
    /// The database that keeps the tokens is encrypted.
    encrypted: bool,
    /// Never held while a server is asked, so a slow one does not keep the user from switching off or removing.
    state: Mutex<State>,
}

fn invalid(key: &str, reason: impl Into<String>) -> Refusal {
    Refusal::Invalid { key: key.into(), reason: reason.into() }
}

fn gone(name: &str) -> Refusal {
    Refusal::Conflict {
        code: "mcp-server-changed".into(),
        reason: format!("{name} was removed or changed meanwhile."),
    }
}

impl McpServers {
    pub fn new(
        storage: ExtensionStorage,
        approvals: Arc<dyn ApprovalStore>,
        blocked: Arc<dyn BlockedCallLog>,
        encrypted: bool,
    ) -> Result<Self, StoreError> {
        let state = match storage.get(STATE)? {
            Some(text) => read(&text, &blocked).unwrap_or_else(|| {
                tracing::warn!("the stored MCP servers cannot be read, so none is in use");
                State { unreadable: true, ..State::default() }
            }),
            None => State::default(),
        };
        let state = Mutex::new(state);
        Ok(Self { description: description(), storage, approvals, blocked, encrypted, state })
    }

    fn state(&self) -> State {
        self.state.lock().expect("the lock is not poisoned").clone()
    }

    /// Stores the changed state, then uses it. A refused change changes nothing. A Session Approval was given for a server
    /// as it was, so it ends with any change to the server.
    fn change(&self, change: impl FnOnce(&mut State) -> Outcome) -> Result<Outcome, StoreError> {
        let mut state = self.state.lock().expect("the lock is not poisoned");
        if state.unreadable {
            return Ok(Err(Refusal::NotReady(UNREADABLE.into())));
        }
        let mut next = state.clone();
        if let Err(refusal) = change(&mut next) {
            return Ok(Err(refusal));
        }
        let kept = |server: &Arc<Server>| next.servers.iter().any(|now| Arc::ptr_eq(now, server));
        for changed in state.servers.iter().filter(|server| !kept(server)) {
            self.approvals.end_connector_approvals(changed.connector())?;
        }
        let stored = Stored {
            on: next.on,
            confirmed: next.confirmed,
            servers: next.servers.iter().map(|server| server.record.clone()).collect(),
        };
        self.storage.set(STATE, &serde_json::to_string(&stored).expect("the state serialises"))?;
        *state = next;
        Ok(Ok(()))
    }

    /// Adds the server once it listed its tools. With the name and the address of a server it takes its place, so the user
    /// can enter another token.
    async fn add(&self, name: &str, url: &str, token: &str) -> Result<Outcome, StoreError> {
        let name = match checked_name(name) {
            Ok(name) => name,
            Err(reason) => return Ok(Err(invalid(NAME, reason))),
        };
        let url = match checked_url(url) {
            Ok(url) => url,
            Err(reason) => return Ok(Err(invalid(URL, reason))),
        };
        let taken = |state: &State| {
            let other = |known: &Arc<Server>| known.record.name == name && known.record.url != url;
            state.servers.iter().any(other).then(|| {
                invalid(
                    NAME,
                    "A server at another address has this name. Choose another, or remove that one first.",
                )
            })
        };
        if let Some(refusal) = taken(&self.state()) {
            return Ok(Err(refusal));
        }
        let token = Some(token.trim()).filter(|token| !token.is_empty()).map(Into::into);
        let record = Record { name: name.clone(), url: url.clone(), token, tools: Vec::new(), left_out: 0 };
        let Ok(server) = Server::new(record, self.blocked.clone()) else {
            return Ok(Err(invalid(URL, "This address cannot be used.")));
        };
        let listed = match server.list_tools().await {
            Ok(listed) => listed,
            Err(e @ McpError::Unauthorized) => return Ok(Err(invalid(TOKEN, format!("{e}.")))),
            Err(e) => return Ok(Err(invalid(URL, format!("{e}.")))),
        };
        self.change(|state| {
            if let Some(refusal) = taken(state) {
                return Err(refusal);
            }
            match state.servers.iter_mut().find(|known| known.record.name == name) {
                Some(known) => *known = Arc::new(server.with_tools(&listed, &known.record.tools)),
                None => state.servers.push(Arc::new(server.with_tools(&listed, &[]))),
            }
            Ok(())
        })
    }

    async fn read_tools(&self, name: &str) -> Result<Outcome, StoreError> {
        let Some(asked) = self.state().servers.into_iter().find(|server| server.record.name == name) else {
            return Ok(Err(Refusal::UnknownAction));
        };
        let listed = match asked.list_tools().await {
            Ok(listed) => listed,
            Err(e) => {
                return Ok(Err(Refusal::Conflict {
                    code: "mcp-server-failed".into(),
                    reason: format!("{e}. The tools stay as they were."),
                }));
            }
        };
        self.change(|state| {
            let same =
                |known: &&mut Arc<Server>| known.record.name == name && known.record.url == asked.record.url;
            let known = state.servers.iter_mut().find(same).ok_or_else(|| gone(name))?;
            *known = Arc::new(known.with_tools(&listed, &known.record.tools));
            Ok(())
        })
    }
}

fn read(text: &str, blocked: &Arc<dyn BlockedCallLog>) -> Option<State> {
    let stored: Stored = serde_json::from_str(text).ok()?;
    let servers = stored.servers.into_iter().map(|record| Server::new(record, blocked.clone()).map(Arc::new));
    let servers = servers.collect::<Result<_, _>>().ok()?;
    Some(State { on: stored.on, confirmed: stored.confirmed, servers, unreadable: false })
}

fn description() -> FeatureDescription {
    FeatureDescription {
        id: ID.into(),
        name: "MCP servers".into(),
        summary: "Tools of servers you add yourself, each call under your Approval.".into(),
        group: FeatureGroup::Connectors,
        overview: include_str!("../feature/overview.md").into(),
        surfaces: vec!["Tool calls in a conversation, each with your Approval".into()],
        requires: Vec::new(),
        reach: vec![
            Reach::new("Sends", "What each call you allow holds, to the server you added."),
            Reach::new(
                "Changes",
                "Whatever a tool of the server does. We did not write these servers and cannot check what they do or \
                 where they send the data on.",
            ),
        ],
        crosses: true,
        applies: Applies::Live,
        icon: Some(Media {
            name: "icon.svg",
            content_type: "image/svg+xml",
            bytes: include_bytes!("../feature/icon.svg"),
            caption: "",
        }),
        screenshots: Vec::new(),
    }
}

/// The key of a tool's field. Neither name can hold a slash.
fn tool_key(server: &str, tool: &str) -> String {
    format!("{server}/{tool}")
}

fn add_fields(encrypted: bool) -> [Field; 3] {
    let kept =
        if encrypted { "" } else { " The database is not encrypted, so it is kept there as plain text." };
    [
        Field::new(NAME, "Name", FieldKind::Text)
            .note("A short name, such as home. Each Approval shows it.")
            .section(ADD),
        Field::new(URL, "Address", FieldKind::Text)
            .note("The address of the server's MCP endpoint, such as https://example.com/mcp.")
            .section(ADD),
        Field::new(TOKEN, "Access token", FieldKind::Password)
            .note(format!(
                "Only when the server needs one. To replace the token of a server, add the server again.{kept}"
            ))
            .section(ADD),
    ]
}

fn server_fields(server: &Server) -> Vec<Field> {
    let name = &server.record.name;
    let mut fields = vec![
        Field::new(&tool_key(name, ""), "Address", FieldKind::Fixed).value(server.origin()).section(name),
    ];
    if server.record.token.is_some() {
        fields.push(
            Field::new(
                &tool_key(name, "/token"),
                "Access token",
                FieldKind::Secret(Some(SecretSource::Stored)),
            )
            .locked(Some("Add the server again to replace it.".into()))
            .section(name),
        );
    }
    fields.extend(server.record.tools.iter().map(|tool| {
        let says = if tool.says_read_only { "The server says that it only reads. " } else { "" };
        Field::new(&tool_key(name, &tool.name), &tool.name, FieldKind::Choice)
            .value(tool.used.value())
            .options(vec![
                FieldOption::new(Use::OutwardAct.value(), "Can change something"),
                FieldOption::new(Use::Lookup.value(), "Only reads"),
                FieldOption::new(Use::Off.value(), "Off"),
            ])
            .note(format!("{says}{}\nArguments, as the model reads them: {}", tool.description, tool.schema))
            .section(name)
    }));
    if server.record.left_out > 0 {
        fields.push(
            Field::new(&tool_key(name, "/left-out"), "Left out", FieldKind::Prose)
                .value(format!(
                    "{} tool(s) of this server have a name or a description of their arguments that the assistant cannot \
                     use.",
                    server.record.left_out
                ))
                .section(name),
        );
    }
    fields
}

#[async_trait]
impl Feature for McpServers {
    fn description(&self) -> &FeatureDescription {
        &self.description
    }

    async fn detail(&self) -> Result<FeatureDetail, StoreError> {
        let State { on, confirmed, servers, unreadable } = self.state();
        let stage = if servers.is_empty() { Stage::NotSetUp } else { Stage::Ready };
        let mut state = FeatureState { confirmed, ..FeatureState::new(stage, on) };
        if unreadable {
            state.problem = Some(UNREADABLE.into());
            let start_again = Action::new("start-again", "Start again", ActionPlace::Remove)
                .note("Removes the stored servers that cannot be read.")
                .confirm("Remove every stored MCP server and its access token from this machine?");
            return Ok(FeatureDetail { state, fields: Vec::new(), actions: vec![start_again] });
        }
        if servers.is_empty() {
            state.status = Some("Needs a server. Add one under Settings.".into());
        }
        let mut fields: Vec<Field> = servers.iter().flat_map(|server| server_fields(server)).collect();
        fields.extend(add_fields(self.encrypted));
        let mut actions = Vec::new();
        for server in &servers {
            let name = &server.record.name;
            actions.push(
                Action::new("read-tools", "Read the tools again", ActionPlace::Settings)
                    .argument(name)
                    .section(name),
            );
            actions.push(
                Action::new("remove", format!("Remove {name}"), ActionPlace::Remove)
                    .argument(name)
                    .note(format!("Removes {name}, its access token and its tools from this machine."))
                    .confirm(format!(
                        "Remove the MCP server {name}? Its access token goes from this machine and still works at the \
                         server. What the server received stays there."
                    )),
            );
        }
        Ok(FeatureDetail { state, fields, actions })
    }

    async fn switch(&self, on: bool) -> Result<Outcome, StoreError> {
        self.change(|state| {
            state.on = on;
            state.confirmed |= on;
            Ok(())
        })
    }

    /// Saves one part of the settings: a new server, or the use of the tools of one.
    async fn save(&self, inputs: &[FieldInput]) -> Result<Outcome, StoreError> {
        let (adding, uses): (Vec<&FieldInput>, Vec<&FieldInput>) =
            inputs.iter().partition(|input| [NAME, URL, TOKEN].contains(&input.key.as_str()));
        if !adding.is_empty() {
            if !uses.is_empty() {
                return Ok(Err(invalid(NAME, "Add a server apart from other changes.")));
            }
            let entered = |key: &str| {
                let input = adding.iter().find(|input| input.key == key);
                input.and_then(|input| input.value.as_deref()).unwrap_or_default()
            };
            return self.add(entered(NAME), entered(URL), entered(TOKEN)).await;
        }
        self.change(|state| {
            for input in uses {
                let unknown = || Refusal::UnknownField(input.key.clone());
                let (name, tool) = input.key.split_once('/').ok_or_else(unknown)?;
                let server = state.servers.iter_mut().find(|server| server.record.name == name);
                let server = server.ok_or_else(unknown)?;
                if !server.record.tools.iter().any(|known| known.name == tool) {
                    return Err(unknown());
                }
                let used = input.value.as_deref().and_then(Use::parse);
                let used = used.ok_or_else(|| invalid(&input.key, "Choose one of the options."))?;
                *server = Arc::new(server.with_use(tool, used));
            }
            Ok(())
        })
    }

    async fn set_secret(&self, key: &str, _: &str) -> Result<Outcome, StoreError> {
        Ok(Err(Refusal::UnknownField(key.into())))
    }

    async fn remove_secret(&self, key: &str) -> Result<Outcome, StoreError> {
        Ok(Err(Refusal::UnknownField(key.into())))
    }

    async fn act(&self, action: &str, argument: Option<&str>) -> Result<Outcome, StoreError> {
        match (action, argument) {
            ("read-tools", Some(name)) => self.read_tools(name).await,
            ("remove", Some(name)) => self.change(|state| {
                let before = state.servers.len();
                state.servers.retain(|known| known.record.name != name);
                if state.servers.len() == before {
                    return Err(gone(name));
                }
                // Switching it on with other servers asks for the confirmation again.
                if state.servers.is_empty() {
                    (state.on, state.confirmed) = (false, false);
                }
                Ok(())
            }),
            ("start-again", _) => {
                let mut state = self.state.lock().expect("the lock is not poisoned");
                if !state.unreadable {
                    return Ok(Err(Refusal::UnknownAction));
                }
                self.storage.remove(STATE)?;
                *state = State::default();
                Ok(Ok(()))
            }
            _ => Ok(Err(Refusal::UnknownAction)),
        }
    }
}

impl AddedConnectors for McpServers {
    fn current(&self) -> Vec<Arc<dyn Connector>> {
        let state = self.state();
        let servers = state.servers.into_iter().filter(|_| state.on);
        servers.map(|server| server as Arc<dyn Connector>).collect()
    }
}
