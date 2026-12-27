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
    AddedConnectors, BlockedCallLog, Connector, ExtensionStorage, StoreError,
};
use serde::{Deserialize, Serialize};

use client::McpError;
use server::{Record, Server, Use, checked_name, checked_url, origin};

/// Whose storage holds the servers, and the Feature's id.
pub const ID: &str = "mcp-servers";

const STATE: &str = "state";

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
    /// The name and origin of each server the user removed. An Approval for a Session names a Connector, so another server
    /// cannot take the name.
    removed: Vec<(String, String)>,
}

struct State {
    on: bool,
    confirmed: bool,
    servers: Vec<Arc<Server>>,
    removed: Vec<(String, String)>,
}

pub struct McpServers {
    description: FeatureDescription,
    storage: ExtensionStorage,
    blocked: Arc<dyn BlockedCallLog>,
    /// The database that keeps the tokens is encrypted.
    encrypted: bool,
    state: Mutex<State>,
    /// One change at a time: a change waits for the server.
    changing: tokio::sync::Mutex<()>,
}

impl McpServers {
    pub fn new(
        storage: ExtensionStorage,
        blocked: Arc<dyn BlockedCallLog>,
        encrypted: bool,
    ) -> Result<Self, String> {
        let stored: Stored = match storage.get(STATE).map_err(|e| e.to_string())? {
            Some(text) => serde_json::from_str(&text)
                .map_err(|_| "the stored MCP servers cannot be read".to_string())?,
            None => Stored::default(),
        };
        let servers = stored
            .servers
            .into_iter()
            .map(|record| Server::new(record, blocked.clone()).map(Arc::new))
            .collect::<Result<_, _>>()?;
        let state = State { on: stored.on, confirmed: stored.confirmed, servers, removed: stored.removed };
        Ok(Self {
            description: description(),
            storage,
            blocked,
            encrypted,
            state: Mutex::new(state),
            changing: tokio::sync::Mutex::default(),
        })
    }

    fn servers(&self) -> Vec<Arc<Server>> {
        self.state.lock().expect("the lock is not poisoned").servers.clone()
    }

    fn server(&self, name: &str) -> Option<Arc<Server>> {
        self.servers().into_iter().find(|server| server.record.name == name)
    }

    /// Stores the changed state, then uses it.
    fn change(&self, change: impl FnOnce(&mut State)) -> Result<(), StoreError> {
        let mut state = self.state.lock().expect("the lock is not poisoned");
        let mut next = State {
            on: state.on,
            confirmed: state.confirmed,
            servers: state.servers.clone(),
            removed: state.removed.clone(),
        };
        change(&mut next);
        let stored = Stored {
            on: next.on,
            confirmed: next.confirmed,
            servers: next.servers.iter().map(|server| server.record.clone()).collect(),
            removed: next.removed.clone(),
        };
        self.storage.set(STATE, &serde_json::to_string(&stored).expect("the state serialises"))?;
        *state = next;
        Ok(())
    }

    /// Puts the server in the place of the one with its name, or last.
    fn put(&self, server: Server) -> Result<(), StoreError> {
        self.change(|state| {
            let server = Arc::new(server);
            match state.servers.iter_mut().find(|known| known.record.name == server.record.name) {
                Some(known) => *known = server,
                None => state.servers.push(server),
            }
        })
    }

    /// Adds the server once it listed its tools. With the name of a server at the same origin it takes its place, so the
    /// user can enter another token.
    async fn add(&self, name: &str, url: &str, token: &str) -> Result<Outcome, StoreError> {
        let invalid = |key: &str, reason: String| Ok(Err(Refusal::Invalid { key: key.into(), reason }));
        let name = match checked_name(name) {
            Ok(name) => name,
            Err(reason) => return invalid(NAME, reason),
        };
        let url = match checked_url(url) {
            Ok(url) => url,
            Err(reason) => return invalid(URL, reason),
        };
        let known = self.server(&name);
        let taken = {
            let state = self.state.lock().expect("the lock is not poisoned");
            let mut used = state.removed.iter().filter(|(used, _)| *used == name).map(|(_, at)| at.clone());
            used.any(|at| at != origin(&url))
        };
        if taken || known.as_ref().is_some_and(|known| known.origin() != origin(&url)) {
            return invalid(NAME, "A server at another address has or had this name. Choose another.".into());
        }
        let token = Some(token.trim()).filter(|token| !token.is_empty()).map(Into::into);
        let tools = known.map(|known| known.record.tools.clone()).unwrap_or_default();
        let record = Record { name, url, token, tools, left_out: 0 };
        let Ok(server) = Server::new(record, self.blocked.clone()) else {
            return invalid(URL, "This address cannot be used.".into());
        };
        match server.with_tools_read().await {
            Ok(server) => self.put(server).map(Ok),
            Err(e @ McpError::Unauthorized) => invalid(TOKEN, format!("{e}.")),
            Err(e) => invalid(URL, format!("{e}.")),
        }
    }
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
            .note(format!("{says}{}", tool.description))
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
        let (on, confirmed) = {
            let state = self.state.lock().expect("the lock is not poisoned");
            (state.on, state.confirmed)
        };
        let servers = self.servers();
        let stage = if servers.is_empty() { Stage::NotSetUp } else { Stage::Ready };
        let mut state = FeatureState { confirmed, ..FeatureState::new(stage, on) };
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
        let _changing = self.changing.lock().await;
        self.change(|state| {
            state.on = on;
            state.confirmed |= on;
        })?;
        Ok(Ok(()))
    }

    /// Saves one part of the settings: a new server, or the use of the tools of one.
    async fn save(&self, inputs: &[FieldInput]) -> Result<Outcome, StoreError> {
        let _changing = self.changing.lock().await;
        let value =
            |key: &str| inputs.iter().find(|input| input.key == key).and_then(|input| input.value.as_deref());
        let mut changed: Vec<Server> = Vec::new();
        for input in inputs.iter().filter(|input| ![NAME, URL, TOKEN].contains(&input.key.as_str())) {
            let named = input.key.split_once('/').and_then(|(server, tool)| {
                let server = self.server(server)?;
                server.record.tools.iter().any(|known| known.name == tool).then_some((server, tool))
            });
            let Some((server, tool)) = named else {
                return Ok(Err(Refusal::UnknownField(input.key.clone())));
            };
            let Some(used) = input.value.as_deref().and_then(Use::parse) else {
                let reason = "Choose one of the options.".into();
                return Ok(Err(Refusal::Invalid { key: input.key.clone(), reason }));
            };
            let uses = [(tool.to_string(), used)];
            match changed.iter_mut().find(|known| known.record.name == server.record.name) {
                Some(known) => *known = known.with_uses(&uses),
                None => changed.push(server.with_uses(&uses)),
            }
        }
        let adds = [NAME, URL, TOKEN].iter().any(|key| value(key).is_some());
        if adds && !changed.is_empty() {
            let reason = "Add a server apart from other changes.".into();
            return Ok(Err(Refusal::Invalid { key: NAME.into(), reason }));
        }
        if adds {
            let entered = |key| value(key).unwrap_or_default();
            return self.add(entered(NAME), entered(URL), entered(TOKEN)).await;
        }
        for server in changed {
            self.put(server)?;
        }
        Ok(Ok(()))
    }

    async fn set_secret(&self, key: &str, _: &str) -> Result<Outcome, StoreError> {
        Ok(Err(Refusal::UnknownField(key.into())))
    }

    async fn remove_secret(&self, key: &str) -> Result<Outcome, StoreError> {
        Ok(Err(Refusal::UnknownField(key.into())))
    }

    async fn act(&self, action: &str, argument: Option<&str>) -> Result<Outcome, StoreError> {
        let _changing = self.changing.lock().await;
        let Some(server) = argument.and_then(|name| self.server(name)) else {
            return Ok(Err(Refusal::UnknownAction));
        };
        match action {
            "read-tools" => match server.with_tools_read().await {
                Ok(read) => self.put(read).map(Ok),
                Err(e) => Ok(Err(Refusal::Conflict {
                    code: "mcp-server-failed".into(),
                    reason: format!("{e}. The tools stay as they were."),
                })),
            },
            "remove" => {
                let name = server.record.name.clone();
                self.change(|state| {
                    state.servers.retain(|known| known.record.name != name);
                    let gone = (name.clone(), server.origin());
                    if !state.removed.contains(&gone) {
                        state.removed.push(gone);
                    }
                    // Switching it on again asks for the confirmation again.
                    if state.servers.is_empty() {
                        (state.on, state.confirmed) = (false, false);
                    }
                })?;
                Ok(Ok(()))
            }
            _ => Ok(Err(Refusal::UnknownAction)),
        }
    }
}

impl AddedConnectors for McpServers {
    fn current(&self) -> Vec<Arc<dyn Connector>> {
        let state = self.state.lock().expect("the lock is not poisoned");
        if !state.on {
            return Vec::new();
        }
        state.servers.iter().map(|server| server.clone() as Arc<dyn Connector>).collect()
    }
}
