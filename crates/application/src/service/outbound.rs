use std::collections::HashMap;
use std::sync::Arc;

use pa_domain::connector::{
    ApprovalChoice, ApprovalStatus, ConnectorTool, Disclosure, Link, LinkKind, ModelTool, PendingApproval,
    ToolCall, ToolExchange, ToolKind, wrap_connector_content,
};
use pa_domain::egress::BlockedCall;
use pa_domain::mail::{GMAIL, is_mail_account};
use pa_domain::model::{ApprovalId, DisclosureId, MessageId, SessionId};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::port::outbound::{
    Acted, AddedConnectors, ApprovalStore, BlockedCallLog, CONNECTOR_REFUSED, Clock, Connector,
    DisclosureStore, MAIL_SIGN_IN_REFUSED, NoAddedConnectors, StoreError,
};

pub const MAY_HAVE_BEEN_MADE: &str = "The call may have been made; check before asking again.";
pub const EDITED_NOTE: &str =
    "The user changed your request before allowing it. The arguments of this call are what was sent.";
pub const NOT_ON_OFFER: &str =
    "That is not a tool on offer, or its arguments are not a JSON object. Nothing was sent.";

/// The turn a call is made in: the Messages it answers, the id its reply will get, and the calls it made before.
/// `context_tainted` is true when the Context the model reads holds a Connector result.
pub struct TurnInProgress<'a> {
    pub session_id: &'a SessionId,
    pub answers: &'a [MessageId],
    pub reply_id: MessageId,
    pub exchanges: &'a [ToolExchange],
    pub context_tainted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Assessment {
    /// The model asked for something that is not on offer, or arguments that are not a JSON object.
    Refused,
    /// A standing Approval covers the call.
    Covered { call: ToolCall, standing: ApprovalId, choice: ApprovalChoice },
    /// The user must answer before the call is made: the request is to be stored, and the turn ends.
    NeedsApproval(Box<PendingApproval>),
    /// A Lookup of the Vault, which reads inside the Custody Boundary (ADR 0037): no Approval, no Disclosure.
    WithinCustody(ToolCall),
    /// The Connector refused the call before the user was asked, such as a change to a Vault note that changed since
    /// the model read it (ADR 0064). Nothing was asked or sent; the exchange tells the model why.
    Declined(ToolExchange),
}

/// The acts a button in the client may send through the port (ADR 0066), by Connector and tool, and the label a Mail
/// Inbox Run puts on the mails it took, under the standing Approval the user gave a button (ADR 0075), Report spam and
/// its undo (ADR 0078), and the Vault's own acts for Inform and its undo (ADR 0081), asked Once. "gmail" stands for
/// every mail account: ask [`lists`].
const BUTTON_ACTS: [(&str, &str); 8] = [
    ("gmail", "archive_message"),
    ("gmail", "unarchive_message"),
    ("gmail", "label_assistant"),
    ("gmail", "report_spam"),
    ("gmail", "unreport_spam"),
    ("vault", "write"),
    ("vault", "edit"),
    ("vault", "trash"),
];

/// Tools only a button path sends, never the model: it is not offered them, and a call it makes anyway is a Blocked
/// Call (ADR 0075, ADR 0078). "gmail" stands for every mail account: ask [`lists`].
const BUTTON_ONLY: [(&str, &str); 3] =
    [("gmail", "label_assistant"), ("gmail", "report_spam"), ("gmail", "unreport_spam")];

/// Whether the model is kept from the tool. Of a mail account other than Gmail it gets the Lookups only: a server this
/// program does not know is changed by the user's own button, never by the model.
fn button_only(connector: &str, tool: &ConnectorTool) -> bool {
    let other_mail = is_mail_account(connector) && connector != GMAIL;
    lists(&BUTTON_ONLY, connector, &tool.name) || (other_mail && tool.kind == ToolKind::OutwardAct)
}

/// Whether a list above names the tool of this Connector. The rules of Gmail are those of every mail account.
fn lists(rule: &[(&str, &str)], connector: &str, tool: &str) -> bool {
    let connector = if is_mail_account(connector) { GMAIL } else { connector };
    rule.contains(&(connector, tool))
}

/// What came of a button act.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ButtonAct {
    /// The Connector answered.
    Sent,
    /// The call failed after its Disclosure was written: it may have been made.
    Failed,
    /// The Connector refused the call after its Disclosure was written. Nothing was changed.
    Refused,
    /// The server of the mail account refused its password after the Disclosure was written. Nothing was changed.
    SignInRefused,
    /// Not a button act, or its Connector is not on offer. Nothing was written or sent.
    NotOnOffer,
}

/// The arguments the user changed a request to, canonical, with their hash and the Connector's diff for them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revision {
    pub arguments: String,
    pub arguments_hash: String,
    pub diff: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ConnectorSetupError {
    #[error("a Connector name is lowercase letters, digits and dashes: '{0}'")]
    Name(String),
    #[error("two Connectors have the name '{0}'")]
    Duplicate(String),
    #[error("two Connector tools have the name '{0}' for the model")]
    DuplicateTool(String),
}

#[derive(Clone)]
struct Offered {
    connector: Arc<dyn Connector>,
    tool: ConnectorTool,
    /// The user added its Connector (ADR 0094).
    added: bool,
}

/// The one place a call to a Connector leaves from (ADR 0020). It refuses a call without an Approval for that exact
/// request, writes the Disclosure before the call is sent, and wraps what comes back as data. Model calls go through
/// the ModelGateway, which ADR 0002 made their one port. Without a Connector the model is offered no tools. A call to
/// a tool that is not on offer is a Blocked Call (ADR 0031): nothing is sent, and it is stored for the user to read.
/// Logs carry connector and tool names, ids and counts only; never arguments or content.
pub struct OutboundPort {
    offered: HashMap<String, Offered>,
    order: Vec<String>,
    added: Arc<dyn AddedConnectors>,
    approvals: Arc<dyn ApprovalStore>,
    disclosures: Arc<dyn DisclosureStore>,
    blocked: Arc<dyn BlockedCallLog>,
    clock: Arc<dyn Clock>,
}

impl Offered {
    /// Whether the model is offered the tool: its Connector is usable and no button path keeps it for itself.
    fn for_model(&self) -> bool {
        self.connector.enabled() && !button_only(self.connector.name(), &self.tool)
    }

    fn as_model_tool(&self) -> ModelTool {
        ModelTool {
            name: model_name(self.connector.as_ref(), &self.tool),
            description: self.tool.description.clone(),
            parameters_schema: self.tool.parameters_schema.clone(),
        }
    }
}

fn model_name(connector: &dyn Connector, tool: &ConnectorTool) -> String {
    format!("{}_{}", connector.name(), tool.name)
}

impl OutboundPort {
    pub fn new(
        connectors: &[Arc<dyn Connector>],
        approvals: Arc<dyn ApprovalStore>,
        disclosures: Arc<dyn DisclosureStore>,
        blocked: Arc<dyn BlockedCallLog>,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, ConnectorSetupError> {
        let mut names = Vec::new();
        let mut offered = HashMap::new();
        let mut order = Vec::new();
        for connector in connectors {
            let name = connector.name().to_string();
            if name.is_empty()
                || !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            {
                return Err(ConnectorSetupError::Name(name));
            }
            if names.contains(&name) {
                return Err(ConnectorSetupError::Duplicate(name));
            }
            names.push(name.clone());
            for tool in connector.tools() {
                let model_name = model_name(connector.as_ref(), &tool);
                if offered.contains_key(&model_name) {
                    return Err(ConnectorSetupError::DuplicateTool(model_name));
                }
                order.push(model_name.clone());
                offered.insert(model_name, Offered { connector: connector.clone(), tool, added: false });
            }
        }
        let added = Arc::new(NoAddedConnectors);
        Ok(Self { offered, order, added, approvals, disclosures, blocked, clock })
    }

    pub fn with_added(self, added: Arc<dyn AddedConnectors>) -> Self {
        Self { added, ..self }
    }

    /// The tools of the Connectors the user added, as they are now.
    fn added(&self) -> Vec<Offered> {
        self.added
            .current()
            .into_iter()
            .flat_map(|connector| {
                let tools = connector.tools();
                tools.into_iter().map(move |tool| Offered { connector: connector.clone(), tool, added: true })
            })
            .collect()
    }

    /// The tool the model calls by `name`. A tool of a Connector we ship comes first, so an added one cannot take its
    /// place.
    fn find(&self, name: &str) -> Option<Offered> {
        self.offered.get(name).cloned().or_else(|| {
            self.added().into_iter().find(|added| model_name(added.connector.as_ref(), &added.tool) == name)
        })
    }

    pub fn added_tools(&self) -> Vec<ModelTool> {
        self.added().iter().filter(|added| added.for_model()).map(Offered::as_model_tool).collect()
    }

    pub fn tools(&self) -> Vec<ModelTool> {
        self.order
            .iter()
            .map(|name| &self.offered[name])
            .filter(|offered| offered.for_model())
            .map(Offered::as_model_tool)
            .collect()
    }

    /// Decides what the model's call needs in the turn. Nothing is sent.
    pub fn assess(&self, turn: &TurnInProgress<'_>, call: &ToolCall) -> Result<Assessment, StoreError> {
        let Some(target) = self.find(&call.name).filter(Offered::for_model) else {
            self.blocked.record(&BlockedCall::tool(
                turn.session_id,
                &call.name,
                &call.arguments,
                self.clock.now(),
            ))?;
            tracing::warn!(session = %turn.session_id, "blocked a call to a tool that is not on offer");
            return Ok(Assessment::Refused);
        };
        let Some(arguments) = canonical_json(&call.arguments) else { return Ok(Assessment::Refused) };
        if target.tool.kind == ToolKind::Lookup && target.connector.within_custody() {
            return Ok(Assessment::WithinCustody(ToolCall { arguments, ..call.clone() }));
        }
        let call = ToolCall { arguments: arguments.clone(), ..call.clone() };
        // ADR 0020 amendment: while the model reads Connector content, in its Context or from a call of this turn,
        // an Outward Act is asked again, even under Always. So is every call to an added Connector (ADR 0094): what a
        // Lookup sends there could be what the content asked for.
        let ask_again = (target.added || target.tool.kind == ToolKind::OutwardAct)
            && (turn.context_tainted || turn.exchanges.iter().any(|e| e.connector_content));
        let connector = target.connector.name();
        if !ask_again
            && let Some(standing) = self.approvals.standing(connector, &target.tool.name, turn.session_id)?
            && target.tool.offered().contains(&standing.choice())
        {
            return Ok(Assessment::Covered { call, standing: standing.id, choice: standing.choice() });
        }
        let diff = match target.connector.preview(&target.tool.name, &arguments) {
            Ok(diff) => diff,
            Err(e) => {
                return Ok(Assessment::Declined(ToolExchange::told(
                    call,
                    format!("The call failed: {}", e.0),
                )));
            }
        };
        let id = ApprovalId::mint();
        Ok(Assessment::NeedsApproval(Box::new(PendingApproval {
            id,
            group: id,
            session_id: turn.session_id.clone(),
            connector: connector.to_string(),
            tool: target.tool.name.clone(),
            kind: target.tool.kind,
            offered: target.tool.offered(),
            arguments_hash: hash(&arguments),
            diff,
            editable: target.tool.editable,
            edited: false,
            call,
            answers: turn.answers.to_vec(),
            reply_id: turn.reply_id,
            exchanges: turn.exchanges.to_vec(),
            requested_at: self.clock.now(),
            status: ApprovalStatus::Pending,
            choice: None,
            reason: None,
            result: None,
            resumed: false,
            progress: None,
        })))
    }

    /// Sends a call a standing Approval covers.
    pub async fn send_covered(
        &self,
        turn: &TurnInProgress<'_>,
        call: &ToolCall,
        standing: ApprovalId,
        choice: ApprovalChoice,
    ) -> Result<ToolExchange, StoreError> {
        let Some(target) = self.find(&call.name) else {
            return Ok(ToolExchange::told(call.clone(), NOT_ON_OFFER));
        };
        self.send(turn.session_id, turn.reply_id, &target, call, standing, choice).await
    }

    /// Sends an Outward Act the user started with a button in the client, under `approval` (ADR 0066). The caller has
    /// decided the Approval; there is no Session and no reply. The Disclosure is written before the call and stays
    /// when the call fails. For a Vault call the Disclosure keeps `disclosed`, which carries less than `arguments` when the call
    /// holds more than the user needs to keep, such as a note; for any other Connector it keeps `arguments`. Only the acts in [`BUTTON_ACTS`] are sent.
    pub async fn send_button_act(
        &self,
        connector: &str,
        tool: &str,
        arguments: &str,
        disclosed: &str,
        approval: ApprovalId,
        choice: ApprovalChoice,
    ) -> Result<ButtonAct, StoreError> {
        let target = self.offered.get(&format!("{connector}_{tool}")).filter(|t| {
            t.connector.enabled()
                && t.connector.name() == connector
                && t.tool.name == tool
                && t.tool.kind == ToolKind::OutwardAct
        });
        let (Some(target), true) = (target, lists(&BUTTON_ACTS, connector, tool)) else {
            return Ok(ButtonAct::NotOnOffer);
        };
        let disclosure = DisclosureId::mint();
        self.disclosures.save(&Disclosure {
            id: disclosure,
            session_id: None,
            reply_id: None,
            connector: connector.to_string(),
            tool: tool.to_string(),
            arguments: if target.connector.within_custody() { disclosed } else { arguments }.to_string(),
            destination: None,
            approval_id: approval,
            choice,
            disclosed_at: self.clock.now(),
        })?;
        tracing::debug!(connector, tool, approval = %approval, "sending a button act");
        let answered = match target.connector.act(tool, arguments).await {
            Some(acted) => acted,
            None => target
                .connector
                .call(tool, arguments)
                .await
                .map(|content| Acted { content, destination: None }),
        };
        Ok(match answered {
            Ok(acted) => {
                // The Vault says where it put a note, so Erase Everything can find it again.
                if let Some(destination) = &acted.destination {
                    self.disclosures.set_destination(disclosure, destination)?;
                }
                ButtonAct::Sent
            }
            Err(e) if e.0 == CONNECTOR_REFUSED => ButtonAct::Refused,
            Err(e) if e.0 == MAIL_SIGN_IN_REFUSED => ButtonAct::SignInRefused,
            // A refused Vault call wrote nothing: its failures are fixed texts about files on this machine.
            Err(_) if target.connector.within_custody() => ButtonAct::Refused,
            Err(e) => {
                tracing::warn!(connector, tool, reason = %e.0, "button act failed");
                ButtonAct::Failed
            }
        })
    }

    /// Reads from the Vault (ADR 0037). Nothing leaves the machine, so there is no Disclosure; what comes back is the
    /// user's note text and reaches the model as marked data. A refusal tells the model its fixed reason.
    pub async fn read_within_custody(&self, session_id: &SessionId, call: &ToolCall) -> ToolExchange {
        let Some(target) = self.offered.get(&call.name).filter(|t| t.connector.within_custody()) else {
            return ToolExchange::told(call.clone(), NOT_ON_OFFER);
        };
        let connector = target.connector.name();
        let tool = &target.tool.name;
        tracing::debug!(session = %session_id, connector, tool, "reading within custody");
        match target.connector.call(tool, &call.arguments).await {
            Ok(content) => ToolExchange {
                call: call.clone(),
                result: wrap_connector_content(connector, tool, &for_the_model(connector, tool, &content)),
                connector_content: true,
                links: mail_links(connector, tool, &content),
            },
            Err(e) => ToolExchange::told(call.clone(), format!("The call failed: {}", e.0)),
        }
    }

    /// What the model is told about a request the user answered. A refusal gives the reason. An allowance sends the
    /// call, unless it was sent before a restart, or the stored arguments no longer match their hash: then nothing is
    /// sent.
    pub async fn resolve(&self, pending: &PendingApproval) -> Result<ToolExchange, StoreError> {
        let call = pending.call.clone();
        if pending.status == ApprovalStatus::Denied {
            let reason = pending.reason.as_ref().map(|r| format!(" Their reason: {r}")).unwrap_or_default();
            return Ok(ToolExchange::told(call, format!("The user declined this request.{reason}")));
        }
        if let Some(result) = &pending.result {
            return Ok(ToolExchange {
                call,
                result: result.clone(),
                connector_content: true,
                // shortcut: the stored result is wrapped, so a call resumed after a restart has no links (ADR 0071);
                // store the links with the result when that matters.
                links: Vec::new(),
            });
        }
        let target = self
            .find(&call.name)
            .filter(|t| t.connector.enabled())
            .filter(|t| t.connector.name() == pending.connector && t.tool.name == pending.tool);
        let choice = pending.choice.filter(|c| *c != ApprovalChoice::Deny);
        let refusal = if target.is_none() || choice.is_none() {
            Some("That call is no longer on offer, so nothing was sent.")
        } else if hash(&call.arguments) != pending.arguments_hash {
            Some("The request changed after the user approved it, so nothing was sent.")
        } else if self.disclosures.exists_for(pending.id)? {
            Some("The call may have been sent before the backend restarted. It was not sent again.")
        } else {
            None
        };
        if let Some(refusal) = refusal {
            tracing::warn!(approval = %pending.id, connector = pending.connector, tool = pending.tool, "refused approved call");
            return Ok(ToolExchange::told(call, refusal));
        }
        let (Some(target), Some(choice)) = (target, choice) else { unreachable!("checked above") };
        let mut exchange =
            self.send(&pending.session_id, pending.reply_id, &target, &call, pending.id, choice).await?;
        if pending.edited {
            exchange.result = format!("{EDITED_NOTE}\n{}", exchange.result);
        }
        self.approvals.record_result(pending.id, &exchange.result)?;
        Ok(exchange)
    }

    /// The user's change to the arguments of a request whose tool allows it (ADR 0099), checked as the model's call was:
    /// a JSON object, then the Connector's `preview`, which also gives the new diff. Nothing is stored or sent.
    pub fn revise(&self, pending: &PendingApproval, arguments: &str) -> Result<Revision, String> {
        let target = self
            .offered
            .get(&pending.call.name)
            .filter(|t| t.connector.name() == pending.connector && t.tool.name == pending.tool);
        let Some(target) = target.filter(|t| t.tool.editable && pending.editable) else {
            return Err("This request cannot be changed.".into());
        };
        let Some(arguments) = canonical_json(arguments) else {
            return Err("The changed request is not a JSON object.".into());
        };
        let diff = target.connector.preview(&target.tool.name, &arguments).map_err(|e| e.0)?;
        Ok(Revision { arguments_hash: hash(&arguments), arguments, diff })
    }

    /// What the client needs to let the user change the arguments of a request, such as the names to choose from. None
    /// when the tool does not allow it.
    pub async fn editor(&self, pending: &PendingApproval) -> Option<String> {
        let target = self.offered.get(&pending.call.name).filter(|t| {
            t.connector.name() == pending.connector && t.tool.name == pending.tool && t.tool.editable
        })?;
        target.connector.editor(&target.tool.name).await
    }

    async fn send(
        &self,
        session_id: &SessionId,
        reply_id: MessageId,
        target: &Offered,
        call: &ToolCall,
        approval: ApprovalId,
        choice: ApprovalChoice,
    ) -> Result<ToolExchange, StoreError> {
        let connector = target.connector.name();
        let tool = &target.tool.name;
        if !target.added && asks_for_a_page(&call.arguments) {
            return Ok(ToolExchange::told(call.clone(), "The call failed, so there is no result."));
        }
        let id = DisclosureId::mint();
        self.disclosures.save(&Disclosure {
            id,
            session_id: Some(session_id.clone()),
            reply_id: Some(reply_id),
            connector: connector.to_string(),
            tool: tool.clone(),
            arguments: call.arguments.clone(),
            destination: None,
            approval_id: approval,
            choice,
            disclosed_at: self.clock.now(),
        })?;
        tracing::debug!(session = %session_id, connector, tool, approval = %approval, "sending");
        let answered = match target.connector.act(tool, &call.arguments).await {
            Some(acted) => acted,
            None => target
                .connector
                .call(tool, &call.arguments)
                .await
                .map(|content| Acted { content, destination: None }),
        };
        Ok(match answered {
            Ok(acted) => {
                if let Some(destination) = &acted.destination {
                    self.disclosures.set_destination(id, destination)?;
                }
                ToolExchange {
                    call: call.clone(),
                    result: wrap_connector_content(
                        connector,
                        tool,
                        &for_the_model(connector, tool, &acted.content),
                    ),
                    connector_content: true,
                    links: mail_links(connector, tool, &acted.content),
                }
            }
            // The Vault's failures are fixed texts about this machine's files, and a refused write wrote nothing.
            Err(e) if target.connector.within_custody() => {
                tracing::warn!(session = %session_id, connector, tool, "vault call refused");
                ToolExchange::told(call.clone(), format!("The call failed: {}", e.0))
            }
            Err(e) => {
                tracing::warn!(session = %session_id, connector, tool, reason = %e.0, "connector call failed");
                // An Outward Act that failed or timed out may still have been made. The note says so and the exchange
                // counts as Connector content, so a retry under a standing Approval asks the user again.
                if target.tool.kind == ToolKind::OutwardAct {
                    ToolExchange {
                        call: call.clone(),
                        result: MAY_HAVE_BEEN_MADE.into(),
                        connector_content: true,
                        links: Vec::new(),
                    }
                } else {
                    // A Connector's failure texts are fixed sentences of ours, never what the service answered.
                    ToolExchange::told(call.clone(), format!("The call failed: {}", e.0))
                }
            }
        })
    }
}

/// `page_token` is how the Mail tab reads on for the user (ADR 0034). No tool schema offers it to the model, and a
/// model that writes it anyway, for example on the word of a mail, gets no call.
fn asks_for_a_page(arguments: &str) -> bool {
    serde_json::from_str::<Value>(arguments).is_ok_and(|v| v.get("page_token").is_some())
}

/// The JSON object with its keys in order at every level, so the same arguments always have the same hash. None
/// when the arguments are not an object.
pub fn canonical_json(arguments: &str) -> Option<String> {
    let text = if arguments.trim().is_empty() { "{}" } else { arguments };
    let value: Value = serde_json::from_str(text).ok()?;
    value.is_object().then(|| write_sorted(&value))
}

fn write_sorted(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let fields: Vec<String> = keys
                .into_iter()
                .map(|key| format!("{}:{}", Value::String(key.clone()), write_sorted(&map[key])))
                .collect();
            format!("{{{}}}", fields.join(","))
        }
        Value::Array(items) => format!("[{}]", items.iter().map(write_sorted).collect::<Vec<_>>().join(",")),
        other => other.to_string(),
    }
}

/// What a Connector result shows the model and the Session. The unsubscribe link of a mail is for the Mail Inbox Run
/// Report only (ADR 0082): it is a stranger's text, and a chat lookup leaves it out.
fn for_the_model(connector: &str, tool: &str, content: &str) -> String {
    if is_mail_account(connector)
        && tool == "get_message"
        && let Ok(Value::Object(mut mail)) = serde_json::from_str(content)
    {
        let Some(link) = mail.remove("unsubscribe_link") else { return content.to_string() };
        // Cut the pair out of the text, so the field order stays: the stored copy is cut at the end, and the sender and
        // subject come first. A key written with quotes cannot be inside a string value, so the pair is the key's.
        let pair = format!("\"unsubscribe_link\":{link}");
        let cut = content.replacen(&format!("{pair},"), "", 1).replacen(&format!(",{pair}"), "", 1);
        if serde_json::from_str::<Value>(&cut).is_ok_and(|v| v.get("unsubscribe_link").is_none()) {
            return cut;
        }
        return Value::Object(mail).to_string();
    }
    content.to_string()
}

/// The mails a read of a mail account returned, for the client to link under the reply: every hit of a search, or the
/// mail read. Nothing for another tool, another Connector, or content that is not the JSON such a Connector writes.
fn mail_links(connector: &str, tool: &str, content: &str) -> Vec<Link> {
    let Ok(content) = serde_json::from_str::<Value>(content) else { return Vec::new() };
    let mails = match tool {
        _ if !is_mail_account(connector) => Vec::new(),
        "search_messages" => content.as_array().cloned().unwrap_or_default(),
        "get_message" => vec![content],
        _ => Vec::new(),
    };
    let text = |mail: &Value, key: &str| mail.get(key).and_then(Value::as_str).map(str::to_string);
    mails
        .iter()
        .filter_map(|mail| {
            Some(Link { kind: LinkKind::Mail, id: text(mail, "id")?, title: text(mail, "subject")? })
        })
        .collect()
}

pub fn hash(canonical_arguments: &str) -> String {
    Sha256::digest(canonical_arguments.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_token_in_a_model_call_is_refused() {
        assert!(asks_for_a_page(r#"{"query":"a","page_token":"x"}"#));
        assert!(!asks_for_a_page(r#"{"query":"a"}"#));
        assert!(!asks_for_a_page("not json"));
    }

    #[test]
    fn canonical_json_sorts_keys_at_every_level_and_refuses_what_is_not_an_object() {
        assert_eq!(
            canonical_json(r#"{"query":"visa","limit":3,"in":{"b":1,"a":[{"d":1,"c":2}]}}"#).unwrap(),
            r#"{"in":{"a":[{"c":2,"d":1}],"b":1},"limit":3,"query":"visa"}"#
        );
        assert_eq!(canonical_json(" ").unwrap(), "{}");
        assert!(canonical_json("[1]").is_none());
        assert!(canonical_json("not json").is_none());
    }

    fn mail(id: &str, title: &str) -> Link {
        Link { kind: LinkKind::Mail, id: id.into(), title: title.into() }
    }

    #[test]
    fn a_gmail_search_links_every_hit_with_its_subject() {
        let hits = r#"[{"id":"m1","from":"a@x","subject":"Invoice","date":"d","snippet":"s"},
                       {"id":"m2","from":"b@x","subject":"","date":"d","snippet":"s"}]"#;

        assert_eq!(mail_links("gmail", "search_messages", hits), [mail("m1", "Invoice"), mail("m2", "")]);
    }

    #[test]
    fn a_mail_of_another_account_is_linked_and_loses_its_unsubscribe_link_as_one_of_gmail() {
        let hits = r#"[{"id":"mail-work_1-a","subject":"Invoice"}]"#;
        let read = r#"{"id":"mail-work_1-a","unsubscribe_link":"https://x","subject":"Invoice"}"#;

        assert_eq!(mail_links("mail-work", "search_messages", hits), [mail("mail-work_1-a", "Invoice")]);
        assert_eq!(mail_links("mail-work", "get_message", read), [mail("mail-work_1-a", "Invoice")]);
        assert_eq!(mail_links("mailer", "get_message", read), []);
        assert!(!for_the_model("mail-work", "get_message", read).contains("unsubscribe"));
    }

    #[test]
    fn a_gmail_read_links_the_mail_it_read() {
        let read = r#"{"id":"m1","thread_id":"t","subject":"Invoice","body":"Pay"}"#;

        assert_eq!(mail_links("gmail", "get_message", read), [mail("m1", "Invoice")]);
    }

    #[test]
    fn another_tool_another_connector_or_text_that_is_not_json_links_nothing() {
        let read = r#"{"id":"m1","subject":"Invoice"}"#;

        assert_eq!(mail_links("gmail", "modify_labels", read), []);
        assert_eq!(mail_links("vault", "get_message", read), []);
        assert_eq!(mail_links("gmail", "search_messages", "Gmail did not answer"), []);
    }
}
