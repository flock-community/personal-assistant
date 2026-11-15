//! The wire types of `session.ws`.

use std::sync::LazyLock;

use chrono::{DateTime, SecondsFormat, Utc};
use pa_application::harness::{Applies, Harness, InvalidSetting, Kind, SPECS, spec_of};
use pa_application::port::inbound::{
    HarnessView, MailLabel, MailMessage, MailSearch, ModelHealth, RelationListing, RoundRun, RoundStatus,
    SendMessages, SessionListItem, SessionView, SuggestionAnswer, Upcoming, VaultSource, VaultView,
};
use pa_application::port::outbound::{MemoryShortfall, ServedModels};
use pa_domain::connector::{ApprovalChoice, Disclosure, PendingApproval, StandingApproval};
use pa_domain::egress::BlockedCall;
use pa_domain::model::{
    ClientGroupRef, Fact, FactId, Message, MessageId, Provenance, Relation, SessionId, UserMessage,
};
use pa_domain::tasks::{Project, Task};
use pa_domain::round::{Round, Suggestion};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Map, Value, json};

static MESSAGE_ID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$").expect("valid pattern")
});

pub(super) fn is_message_id(id: &str) -> bool {
    MESSAGE_ID.is_match(id)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SendMessagesDto {
    session_id: Option<String>,
    client_group_ref: Option<String>,
    messages: Vec<UserMessageDto>,
}

/// `messageId` is minted by the client and is the idempotency key. `authoredAt` is capture time on the device.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserMessageDto {
    message_id: String,
    authored_at: String,
    text: String,
    braindump: Option<bool>,
}

/// The user Messages a failed reply answered, to answer again (ADR 0028).
#[derive(Deserialize)]
pub(super) struct RetryReplyDto {
    answers: Vec<String>,
}

impl RetryReplyDto {
    /// The ids, or the description of the Problem that refuses them.
    pub fn ids(&self) -> Result<Vec<MessageId>, String> {
        self.answers
            .iter()
            .enumerate()
            .map(|(i, id)| {
                id.parse().map(MessageId).map_err(|_| format!("answers[{i}]")).and_then(|parsed| {
                    if MESSAGE_ID.is_match(id) { Ok(parsed) } else { Err(format!("answers[{i}]")) }
                })
            })
            .collect()
    }
}

#[derive(Deserialize)]
pub(super) struct FindFactsDto {
    pub request: String,
}

/// The Facts the user confirmed in the client (ADR 0013).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct EraseFactsDto {
    fact_ids: Vec<String>,
}

impl EraseFactsDto {
    /// The ids, or the description of the Problem that refuses them.
    pub fn ids(&self) -> Result<Vec<FactId>, String> {
        self.fact_ids
            .iter()
            .enumerate()
            .map(|(i, id)| id.parse().map(FactId).map_err(|_| format!("factIds[{i}]")))
            .collect()
    }
}

/// A Fact as the erase confirmation shows it. `validTo` is set on a superseded Fact.
pub(super) fn erasable_fact(fact: &Fact) -> Value {
    json!({
        "factId": fact.id.to_string(),
        "statement": fact.statement,
        "provenance": match fact.provenance {
            Provenance::Asserted => "ASSERTED",
            Provenance::Inferred => "INFERRED",
            Provenance::Confirmed => "CONFIRMED",
        },
        "validFrom": instant(fact.valid_from),
        "validTo": fact.valid_to.map(instant),
    })
}

#[derive(Deserialize)]
pub(super) struct NameDto {
    pub name: String,
}

pub(super) fn relation(relation: &Relation) -> Value {
    json!({ "relationId": relation.id.to_string(), "name": relation.name })
}

#[derive(Deserialize)]
pub(super) struct DraftDto {
    pub title: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TaskDraftDto {
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub project_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct AssignmentDto {
    pub project_id: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct PositionDto {
    pub position: usize,
}

pub(super) fn project(project: &Project) -> Value {
    json!({ "projectId": project.id.to_string(), "title": project.title, "description": project.description })
}

pub(super) fn task(task: &Task) -> Value {
    json!({
        "taskId": task.id.to_string(),
        "projectId": task.project.map(|id| id.to_string()),
        "title": task.title,
        "description": task.description,
    })
}

/// A Relation as the client lists it (ADR 0033). `facts` counts the Facts about it that are not links.
pub(super) fn relation_listing(listing: &RelationListing) -> Value {
    json!({
        "relationId": listing.relation.id.to_string(),
        "name": listing.relation.name,
        "facts": listing.facts,
        "links": listing.links.iter().map(|link| json!({
            "factId": link.fact.id.to_string(),
            "statement": link.fact.statement,
            "relationId": link.other.id.to_string(),
            "name": link.other.name,
        })).collect::<Vec<_>>(),
    })
}

#[derive(Deserialize)]
pub(super) struct OpenSessionRequest {
    pub onboarding: bool,
}

impl SendMessagesDto {
    /// The command, or the code and description of the Problem that refuses it.
    pub fn into_command(self) -> Result<SendMessages, (&'static str, String)> {
        let invalid: Vec<String> = self
            .messages
            .iter()
            .enumerate()
            .filter(|(_, m)| !MESSAGE_ID.is_match(&m.message_id))
            .map(|(i, _)| format!("messages[{i}].messageId"))
            .collect();
        if !invalid.is_empty() {
            return Err(("invalid-fields", invalid.join(", ")));
        }
        let messages = self
            .messages
            .into_iter()
            .map(|m| {
                let authored_at = DateTime::parse_from_rfc3339(&m.authored_at)
                    .map_err(|e| ("invalid-authored-at", e.to_string()))?
                    .with_timezone(&Utc);
                let id = m.message_id.parse().map_err(|_| ("invalid-fields", "messageId".to_string()))?;
                Ok(UserMessage {
                    id: MessageId(id),
                    authored_at,
                    text: m.text,
                    braindump: m.braindump == Some(true),
                })
            })
            .collect::<Result<_, _>>()?;
        Ok(SendMessages {
            session_id: self.session_id.map(SessionId),
            client_group_ref: self.client_group_ref.map(ClientGroupRef),
            messages,
        })
    }
}

pub(crate) fn instant(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}

pub(super) fn session(view: &SessionView) -> Value {
    let session = &view.session;
    json!({
        "sessionId": session.id.0,
        "openedAt": instant(session.opened_at),
        "closedAt": session.closed_at.map(instant),
        "thread": view.thread,
        "title": session.title,
        "messages": session.messages.iter().filter_map(|m| message(m, view)).collect::<Vec<_>>(),
    })
}

// A Session does not list its Connector exchanges: they are not part of the client contract.
fn message(message: &Message, view: &SessionView) -> Option<Value> {
    Some(match message {
        Message::User(m) => json!({
            "role": "USER",
            "messageId": m.id.to_string(),
            "authoredAt": instant(m.authored_at),
            "text": m.text,
            "braindump": m.braindump,
        }),
        Message::Exchange(_) => return None,
        Message::Assistant(m) => json!({
            "role": "ASSISTANT",
            "messageId": m.id.to_string(),
            "authoredAt": instant(m.authored_at),
            "text": m.text,
            "answers": m.answers.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "recalled": m.recalled.iter().filter_map(|id| view.recalled.get(id)).map(|f| json!({
                "validFrom": instant(f.valid_from),
                "statement": f.statement,
            })).collect::<Vec<_>>(),
        }),
    })
}

pub(super) fn session_summary(listed: &SessionListItem) -> Value {
    json!({
        "sessionId": listed.id.0,
        "openedAt": instant(listed.opened_at),
        "closedAt": listed.closed_at.map(instant),
        "thread": listed.thread,
        "title": listed.title,
    })
}

#[derive(Deserialize)]
pub(super) struct ApprovalAnswerDto {
    pub choice: String,
    pub reason: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct ModelChoiceDto {
    pub name: String,
}

/// What the user is asked to approve: the exact arguments the Connector receives, keys sorted, to be shown in full.
pub(crate) fn approval_request(approval: &PendingApproval) -> Value {
    json!({
        "approvalId": approval.id.to_string(),
        "sessionId": approval.session_id.0,
        "connector": approval.connector,
        "tool": approval.tool,
        "kind": approval.kind.name(),
        "arguments": approval.call.arguments,
        "offered": ApprovalChoice::ALL.iter().filter(|c| approval.offered.contains(c)).map(|c| c.name()).collect::<Vec<_>>(),
        "requestedAt": instant(approval.requested_at),
    })
}

/// The recorded answer. `choice` is absent for a withdrawn request.
pub(super) fn approval_decision(approval: &PendingApproval) -> Value {
    json!({
        "approvalId": approval.id.to_string(),
        "status": approval.status.name(),
        "choice": approval.choice.map(ApprovalChoice::name),
        "reason": approval.reason,
    })
}

pub(super) fn standing_approval(standing: &StandingApproval) -> Value {
    json!({
        "standingId": standing.id.to_string(),
        "connector": standing.connector,
        "tool": standing.tool,
        "grantedAt": instant(standing.granted_at),
    })
}

pub(crate) fn disclosure(disclosure: &Disclosure) -> Value {
    json!({
        "disclosureId": disclosure.id.to_string(),
        "sessionId": disclosure.session_id.0,
        "replyId": disclosure.reply_id.to_string(),
        "connector": disclosure.connector,
        "tool": disclosure.tool,
        "arguments": disclosure.arguments,
        "approvalId": disclosure.approval_id.to_string(),
        "choice": disclosure.choice.name(),
        "disclosedAt": instant(disclosure.disclosed_at),
    })
}

pub(super) fn blocked_call(call: &BlockedCall) -> Value {
    json!({
        "kind": call.kind.name(),
        "target": call.target,
        "arguments": call.arguments,
        "sessionId": call.session_id.as_ref().map(|s| s.0.as_str()),
        "blockedAt": instant(call.blocked_at),
    })
}

pub(super) fn model_list(models: &ServedModels) -> Value {
    json!({ "current": models.current, "available": models.available })
}

/// A refusal for memory as the contract's MemoryShortfall (ADR 0028).
pub(crate) fn memory_shortfall(shortfall: &MemoryShortfall) -> Value {
    json!({
        "model": shortfall.model,
        "modelGb": shortfall.model_gb,
        "ceilingGb": shortfall.ceiling_gb,
        "fits": shortfall.fits,
        "sizeUnknown": shortfall.size_unknown,
        "at": instant(shortfall.at),
    })
}

pub(super) fn model_health(health: &ModelHealth) -> Value {
    json!({ "shortfall": health.shortfall.as_ref().map(memory_shortfall), "waiting": health.waiting })
}

/// `start` keeps the offset of the zone, so a client reads the wall-clock time the model's calendar block shows.
pub(super) fn calendar(upcoming: &Upcoming) -> Value {
    let events = upcoming.events.as_ref().map(|events| {
        events
            .iter()
            .map(|event| {
                json!({
                    "title": event.title,
                    "start": event.start.with_timezone(&upcoming.zone).to_rfc3339_opts(SecondsFormat::Secs, false),
                    "end": event.end.with_timezone(&upcoming.zone).to_rfc3339_opts(SecondsFormat::Secs, false),
                    "allDay": event.all_day,
                    "location": event.location,
                })
            })
            .collect::<Vec<_>>()
    });
    json!({ "configured": upcoming.configured, "events": events })
}

pub(super) fn mail_labels(configured: bool, labels: &[MailLabel]) -> Value {
    let labels: Vec<_> =
        labels.iter().map(|l| json!({ "id": l.id, "name": l.name, "kind": l.kind })).collect();
    json!({ "configured": configured, "labels": labels })
}

pub(super) fn mail_list(configured: bool, found: &MailSearch) -> Value {
    let messages: Vec<_> = found
        .messages
        .iter()
        .map(|m| json!({ "id": m.id, "from": m.from, "subject": m.subject, "date": m.date, "snippet": m.snippet }))
        .collect();
    json!({ "configured": configured, "messages": messages, "next": found.next, "capped": found.capped })
}

pub(super) fn mail_message(m: &MailMessage) -> Value {
    json!({
        "id": m.id, "from": m.from, "to": m.to, "subject": m.subject, "date": m.date, "body": m.body,
        "truncated": m.truncated,
    })
}

fn camel(snake: &str) -> String {
    let mut out = String::with_capacity(snake.len());
    let mut upper = false;
    for c in snake.chars() {
        match (c, upper) {
            ('_', _) => upper = true,
            (c, true) => {
                out.extend(c.to_uppercase());
                upper = false;
            }
            (c, false) => out.push(c),
        }
    }
    out
}

fn snake(camel: &str) -> String {
    camel
        .chars()
        .flat_map(|c| if c.is_uppercase() { vec!['_', c.to_ascii_lowercase()] } else { vec![c] })
        .collect()
}

/// The contract's HarnessSettings: the keys of `config.toml` nested as there, in camelCase, each value typed.
fn harness_settings(harness: &Harness) -> Value {
    let mut root = Map::new();
    for (key, text) in harness.values() {
        let value = match spec_of(key).map(|spec| spec.kind) {
            Some(Kind::Switch) => Value::Bool(text == "true"),
            Some(Kind::Count) => text.parse::<u64>().map(Value::from).unwrap_or(Value::Null),
            Some(Kind::Number) => text.parse::<f64>().map(Value::from).unwrap_or(Value::Null),
            _ => Value::String(text),
        };
        let path: Vec<String> = key.split('.').map(camel).collect();
        let (last, parents) = path.split_last().expect("a key has a name");
        let mut node = &mut root;
        for parent in parents {
            node = node
                .entry(parent.clone())
                .or_insert_with(|| Value::Object(Map::new()))
                .as_object_mut()
                .expect("a section is an object");
        }
        node.insert(last.clone(), value);
    }
    Value::Object(root)
}

pub(super) fn harness_view(view: &HarnessView) -> Value {
    json!({
        "settings": harness_settings(&view.saved),
        "defaults": harness_settings(&view.defaults),
        "overridden": view.overridden,
        "restartPending": view.restart_pending,
        "atRestart": SPECS
            .iter()
            .filter(|spec| spec.applies == Applies::AtRestart)
            .map(|spec| spec.key)
            .collect::<Vec<_>>(),
        "fixed": view.fixed.iter().map(|(key, value)| json!({ "key": key, "value": value })).collect::<Vec<_>>(),
        "secrets": view.secrets.iter().map(|secret| json!({ "name": secret.name, "source": secret.source, "set": secret.set })).collect::<Vec<_>>(),
    })
}

/// The values of a HarnessSettings body, by their key in `config.toml`. Any part of it may be left out.
pub(super) fn harness_values(body: &Value) -> Result<Vec<(String, String)>, InvalidSetting> {
    fn walk(prefix: &str, value: &Value, out: &mut Vec<(String, String)>) -> Result<(), InvalidSetting> {
        let refused = |reason: &str| InvalidSetting { key: prefix.to_string(), reason: reason.to_string() };
        match value {
            Value::Object(fields) => {
                for (name, field) in fields {
                    let key =
                        if prefix.is_empty() { snake(name) } else { format!("{prefix}.{}", snake(name)) };
                    walk(&key, field, out)?;
                }
            }
            Value::Bool(b) => out.push((prefix.to_string(), b.to_string())),
            Value::Number(n) => out.push((prefix.to_string(), n.to_string())),
            Value::String(text) => out.push((prefix.to_string(), text.clone())),
            Value::Null | Value::Array(_) if prefix.is_empty() => return Err(refused("must be an object")),
            Value::Null | Value::Array(_) => return Err(refused("must be a value")),
        }
        Ok(())
    }
    let mut out = Vec::new();
    if !body.is_object() {
        return Err(InvalidSetting { key: String::new(), reason: "must be an object".into() });
    }
    walk("", body, &mut out)?;
    Ok(out)
}

/// The Vault the user chooses (ADR 0037). A blank `path` turns the Vault off.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct VaultChoiceDto {
    pub path: String,
    #[serde(default)]
    pub writable_folder: Option<String>,
}

pub(super) fn vault(view: &VaultView) -> Value {
    let source = match view.source {
        VaultSource::Saved => "SAVED",
        VaultSource::Configuration => "CONFIGURATION",
        VaultSource::None => "NONE",
    };
    json!({
        "path": view.path,
        "writableFolder": view.writable_folder,
        "source": source,
        "available": view.available,
    })
}

/// The user's answer to a Suggestion (ADR 0040). `answer` is ACCEPT, DISMISS or SNOOZE; `snooze_hours` counts for
/// SNOOZE only.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SuggestionAnswerDto {
    pub answer: String,
    #[serde(default)]
    pub feedback: Option<String>,
    #[serde(default)]
    pub snooze_hours: Option<u32>,
}

impl SuggestionAnswerDto {
    pub fn into_answer(self) -> Option<SuggestionAnswer> {
        let feedback = self.feedback;
        Some(match self.answer.as_str() {
            "ACCEPT" => SuggestionAnswer::Accept { feedback },
            "DISMISS" => SuggestionAnswer::Dismiss { feedback },
            "SNOOZE" => SuggestionAnswer::Snooze { hours: self.snooze_hours.unwrap_or(24), feedback },
            _ => return None,
        })
    }
}

fn upper(name: &str) -> String {
    name.to_uppercase()
}

pub(super) fn suggestion(s: &Suggestion) -> Value {
    json!({
        "id": s.id.to_string(),
        "createdAt": instant(s.created_at),
        "kind": upper(s.kind.name()),
        "title": s.title,
        "body": s.body,
        "rationale": s.rationale,
        "refs": s.refs.iter().map(|r| json!({ "kind": upper(r.kind.name()), "path": r.path, "text": r.text })).collect::<Vec<_>>(),
        "status": upper(s.status.name()),
        "statusAt": s.status_at.map(instant),
        "feedback": s.feedback,
        "snoozeUntil": s.snooze_until.map(instant),
    })
}

pub(super) fn round(r: &Round) -> Value {
    json!({
        "id": r.id.to_string(),
        "startedAt": instant(r.started_at),
        "endedAt": instant(r.ended_at),
        "outcome": upper(r.outcome.name()),
        "notes": r.notes,
        "tasks": r.tasks,
        "suggestions": r.suggestions,
        "model": r.model,
    })
}

pub(super) fn round_status(status: &RoundStatus) -> Value {
    json!({
        "enabled": status.enabled,
        "last": status.last.as_ref().map(round),
        "nextDueAt": status.next_due_at.map(instant),
        "quiet": status.quiet,
        "openCount": status.open,
    })
}

pub(super) fn round_run(run: &RoundRun) -> Value {
    match run {
        RoundRun::Ran(r) => json!({ "ran": true, "round": round(r), "skipped": null }),
        RoundRun::Skipped(skip) => json!({ "ran": false, "round": null, "skipped": skip.name() }),
    }
}
