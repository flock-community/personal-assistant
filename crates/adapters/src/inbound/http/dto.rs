//! The wire types of `session.ws`.

use std::collections::HashMap;
use std::sync::LazyLock;

use chrono::{DateTime, SecondsFormat, Utc};
use pa_application::harness::{Applies, Harness, InvalidSetting, Kind, SPECS, spec_of};
use pa_application::port::inbound::{
    AlwaysWithheld, HarnessView, MailActRequest, MailDraft, MailLabel, MailMessage, MailSearch, ModelHealth,
    NotebookReading, RelatedPages, RelatedReason, RelationListing, RoundRun, RoundStatus, SendMessages,
    SessionListItem, SessionView, StoredAssist, SyncView, TranscriptionView, Upcoming, VaultSource,
    VaultView,
};
use pa_application::port::outbound::{InstallState, MemoryShortfall, ServedModels, SpeechServerState};
use pa_application::transcription::SPEECH_MODELS;
use pa_contract::model as wire;
use pa_contract::model::retry_request::RetryRequest;
use pa_domain::attachment::Attachment;
use pa_domain::connector::{ApprovalChoice, Disclosure, LinkKind, PendingApproval, StandingApproval};
use pa_domain::egress::BlockedCall;
use pa_domain::mail::{MailAssistFailure, MailProposal, MailVerdict};
use pa_domain::model::{
    AttachmentId, ClientGroupRef, Fact, FactId, Message, MessageId, ModeId, Provenance, Relation, SessionId,
    UserMessage,
};
use pa_domain::round::{Round, RoundBrief};
use pa_domain::tasks::{Kept, Project, Subtask, Task, Unkept};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Map, Value, json};

static MESSAGE_ID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$").expect("valid pattern")
});

pub(super) fn is_message_id(id: &str) -> bool {
    MESSAGE_ID.is_match(id)
}

/// Percent-encoded UTF-8 as the client sends a file name in a header; a malformed escape stays as it is.
pub(super) fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes.get(i + 1..i + 3).and_then(|h| str::from_utf8(h).ok());
        match (bytes[i], hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// RFC 5987 encoding for `filename*`: every byte outside the unreserved set is escaped.
pub(super) fn percent_encoded(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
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
    /// Absent, or a Mode the catalog does not know, means the default for a new Session; never refused (ADR 0042).
    mode: Option<String>,
    /// The uploads sent with the Message (ADR 0059). Only `attachmentId` is read: the rest is what the upload stored.
    attachments: Option<Vec<AttachmentRefDto>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AttachmentRefDto {
    attachment_id: String,
}

/// The user Messages a failed reply answered, to answer again (ADR 0052): the ids, or the description of the Problem
/// that refuses them. The generated `validate` names the fields the pattern refuses, in the contract's own words.
pub(super) fn retry_ids(request: &RetryRequest) -> Result<Vec<MessageId>, String> {
    if let Some(field) = request.validate().into_iter().next() {
        return Err(field);
    }
    request
        .answers
        .iter()
        .enumerate()
        .map(|(i, id)| id.value.parse().map(MessageId).map_err(|_| format!("answers[{i}]")))
        .collect()
}

/// What the user typed to confirm Erase Everything (ADR 0041).
#[derive(Deserialize)]
pub(super) struct EraseEverythingDto {
    pub confirmation: String,
    /// Also the notes the assistant wrote in the Vault. Off when left out.
    #[serde(default, rename = "vaultNotes")]
    pub vault_notes: Option<bool>,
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
    pub due: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct TaskChangeDto {
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub due: Option<String>,
    pub base: Option<TaskBaseDto>,
}

#[derive(Deserialize)]
pub(super) struct TaskBaseDto {
    pub title: String,
    pub description: String,
    pub due: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct AssignmentDto {
    pub project_id: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct DoneDto {
    pub done: bool,
}

#[derive(Deserialize)]
pub(super) struct ArchivedDto {
    pub archived: bool,
}

#[derive(Deserialize)]
pub(super) struct PositionDto {
    pub position: usize,
}

pub(super) fn project(project: &Project) -> Value {
    json!({ "projectId": project.id.to_string(), "title": project.title, "description": project.description, "archived": project.archived, "linked": project.link.as_ref().map(|l| &l.connector) })
}

pub(super) fn task(task: &Task) -> Value {
    json!({
        "taskId": task.id.to_string(),
        "projectId": task.project.map(|id| id.to_string()),
        "title": task.title,
        "description": task.description,
        "done": task.done,
        "due": task.due.map(|day| day.to_string()),
        "linked": task.link.as_ref().map(|l| &l.connector),
        "pending": task.waiting(),
        "deleting": task.link.as_ref().is_some_and(|l| l.deleting),
        "notice": notice(task.link.as_ref()),
        "repeats": task.repeats,
        "replaced": replaced(task.link.as_ref()),
    })
}

pub(super) fn subtask(subtask: &Subtask) -> Value {
    json!({
        "subtaskId": subtask.id.to_string(),
        "taskId": subtask.task.to_string(),
        "title": subtask.title,
        "description": subtask.description,
        "done": subtask.done,
        "due": subtask.due.map(|day| day.to_string()),
        "linked": subtask.link.as_ref().map(|l| &l.connector),
        "pending": subtask.waiting(),
        "deleting": subtask.link.as_ref().is_some_and(|l| l.deleting),
        "notice": notice(subtask.link.as_ref()),
        "repeats": subtask.repeats,
        "replaced": replaced(subtask.link.as_ref()),
        "below": subtask.below.iter().map(ToString::to_string).collect::<Vec<_>>(),
    })
}

/// What a Sync tells the user about a delete they made, or null.
fn notice(link: Option<&pa_domain::tasks::Link>) -> Value {
    match link.and_then(|l| l.notice) {
        Some(pa_domain::tasks::Notice::DeleteFailed) => "delete-failed".into(),
        Some(pa_domain::tasks::Notice::ChangedAtConnector) => "changed-at-connector".into(),
        None => Value::Null,
    }
}

/// The user's replaced values, or null when none. A due day the user had cleared is the empty string.
fn replaced(link: Option<&pa_domain::tasks::Link>) -> Value {
    let Some(replaced) = link.map(|l| &l.replaced).filter(|r| !r.is_empty()) else { return Value::Null };
    json!({
        "title": replaced.title,
        "description": replaced.description,
        "due": replaced.due.map(|due| due.map(|day| day.to_string()).unwrap_or_default()),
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
        "addresses": listing.addresses,
        "mailQuery": listing.mail_query,
    })
}

pub(super) fn notebook(reading: &NotebookReading) -> Value {
    let pages: Vec<Value> = reading
        .pages
        .iter()
        .map(|page| {
            json!({
                "title": page.title,
                "kind": page.kind.label(),
                "markdown": page.markdown,
                "mailQuery": page.mail_query,
            })
        })
        .collect();
    json!({ "markdown": reading.markdown, "pages": pages })
}

pub(super) fn related_pages(related: &RelatedPages) -> Value {
    json!({
        "pages": related.pages.iter().map(|page| json!({
            "title": page.title,
            "kind": page.kind.label(),
            "reason": match page.reason {
                RelatedReason::Sender => "SENDER",
                RelatedReason::Topic => "TOPIC",
            },
        })).collect::<Vec<_>>(),
        "sender": {
            "address": related.sender.address,
            "relationId": related.sender.relation.as_ref().map(|r| r.id.to_string()),
            "name": related.sender.relation.as_ref().map(|r| r.name.clone()),
            "unconfirmed": related.sender.unconfirmed,
        },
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
            .flat_map(|(i, m)| {
                let message =
                    (!MESSAGE_ID.is_match(&m.message_id)).then(|| format!("messages[{i}].messageId"));
                let attachments = m
                    .attachments
                    .iter()
                    .flatten()
                    .enumerate()
                    .filter(|(_, a)| !MESSAGE_ID.is_match(&a.attachment_id))
                    .map(move |(j, _)| format!("messages[{i}].attachments[{j}].attachmentId"));
                message.into_iter().chain(attachments)
            })
            .collect();
        if !invalid.is_empty() {
            return Err(("invalid-fields", invalid.join(", ")));
        }
        let mut attached = HashMap::new();
        let messages = self
            .messages
            .into_iter()
            .map(|m| {
                let authored_at = DateTime::parse_from_rfc3339(&m.authored_at)
                    .map_err(|e| ("invalid-authored-at", e.to_string()))?
                    .with_timezone(&Utc);
                let id = m.message_id.parse().map_err(|_| ("invalid-fields", "messageId".to_string()))?;
                let ids: Vec<AttachmentId> = m
                    .attachments
                    .iter()
                    .flatten()
                    .map(|a| a.attachment_id.parse().map(AttachmentId))
                    .collect::<Result<_, _>>()
                    .map_err(|_| ("invalid-fields", "attachmentId".to_string()))?;
                if !ids.is_empty() {
                    attached.insert(MessageId(id), ids);
                }
                Ok(UserMessage {
                    id: MessageId(id),
                    authored_at,
                    text: m.text,
                    // An unknown Mode is stored in the default, never refused: the capture must not be lost (ADR 0043).
                    mode: m.mode.map_or_else(ModeId::unspecified, ModeId),
                    attachments: Vec::new(),
                })
            })
            .collect::<Result<_, _>>()?;
        Ok(SendMessages {
            attached,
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
    to_wire(wire::session::Session {
        session_id: wire::session_id::SessionId { value: session.id.0.clone() },
        opened_at: wire_instant(session.opened_at),
        closed_at: session.closed_at.map(wire_instant),
        thread: view.thread.clone(),
        title: session.title.clone(),
        messages: session.messages.iter().filter_map(|m| message(m, view)).collect(),
        mail: view
            .mail
            .as_ref()
            .map(|mail| wire::session_mail::SessionMail { mail_id: mail.mail_id.clone() }),
    })
}

fn to_wire(value: impl serde::Serialize) -> Value {
    serde_json::to_value(value).expect("a wire type has string keys")
}

fn wire_instant(at: DateTime<Utc>) -> wire::instant::Instant {
    wire::instant::Instant { value: instant(at) }
}

fn wire_message_id(id: &MessageId) -> wire::message_id::MessageId {
    wire::message_id::MessageId { value: id.to_string() }
}

// A Session does not list its Connector exchanges: they are not part of the client contract.
fn message(message: &Message, view: &SessionView) -> Option<wire::message::Message> {
    Some(match message {
        Message::User(m) => wire::message::Message::UserMessage(wire::user_message::UserMessage {
            role: wire::role::Role::USER,
            message_id: wire_message_id(&m.id),
            authored_at: wire_instant(m.authored_at),
            text: m.text.clone(),
            mode: Some(m.mode.0.clone()),
            attachments: Some(m.attachments.iter().map(wire_attachment).collect()),
            interrupted: Some(view.session.interrupted.contains(&m.id)),
        }),
        Message::Exchange(_) => return None,
        Message::Assistant(m) => {
            wire::message::Message::AssistantMessage(wire::assistant_message::AssistantMessage {
                role: wire::role::Role::ASSISTANT,
                message_id: wire_message_id(&m.id),
                authored_at: wire_instant(m.authored_at),
                text: m.text.clone(),
                answers: m.answers.iter().map(wire_message_id).collect(),
                recalled: m
                    .recalled
                    .iter()
                    .filter_map(|id| view.recalled.get(id))
                    .map(|f| wire::recalled_fact::RecalledFact {
                        valid_from: wire_instant(f.valid_from),
                        statement: f.statement.clone(),
                    })
                    .collect(),
                links: view
                    .links
                    .get(&m.id)
                    .into_iter()
                    .flatten()
                    .map(|l| wire::link::Link {
                        kind: match l.kind {
                            LinkKind::Task => wire::link_kind::LinkKind::TASK,
                            LinkKind::Mail => wire::link_kind::LinkKind::MAIL,
                        },
                        id: l.id.clone(),
                        title: l.title.clone(),
                    })
                    .collect(),
            })
        }
    })
}

/// An Attachment as the client lists it (ADR 0059); its bytes are at `GET /attachments/{id}`.
pub(super) fn attachment(a: &Attachment) -> Value {
    to_wire(wire_attachment(a))
}

fn wire_attachment(a: &Attachment) -> wire::attachment::Attachment {
    use wire::attachment_kind::AttachmentKind as Kind;
    wire::attachment::Attachment {
        attachment_id: wire::attachment_id::AttachmentId { value: a.id.to_string() },
        name: a.name.clone(),
        media_type: a.media_type.clone(),
        size: a.size as i64,
        kind: match a.kind {
            pa_domain::attachment::AttachmentKind::Image => Kind::IMAGE,
            pa_domain::attachment::AttachmentKind::Video => Kind::VIDEO,
            pa_domain::attachment::AttachmentKind::Document => Kind::DOCUMENT,
            pa_domain::attachment::AttachmentKind::File => Kind::FILE,
        },
    }
}

pub(super) fn session_summary(listed: &SessionListItem) -> Value {
    to_wire(wire::session_summary::SessionSummary {
        session_id: wire::session_id::SessionId { value: listed.id.0.clone() },
        opened_at: wire_instant(listed.opened_at),
        closed_at: listed.closed_at.map(wire_instant),
        thread: listed.thread.clone(),
        title: listed.title.clone(),
        last_activity_at: wire_instant(listed.last_activity_at),
    })
}

#[derive(Deserialize)]
pub(super) struct ApprovalAnswerDto {
    pub choice: String,
    pub reason: Option<String>,
}

/// What the user is asked to approve: the exact arguments the Connector receives, keys sorted, to be shown in full.
pub(crate) fn approval_request(approval: &PendingApproval) -> Value {
    json!({
        "approvalId": approval.id.to_string(),
        "group": approval.group.to_string(),
        "sessionId": approval.session_id.0,
        "connector": approval.connector,
        "tool": approval.tool,
        "kind": approval.kind.name(),
        "arguments": approval.call.arguments,
        "diff": approval.diff,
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
        "origin": standing.origin.name().to_uppercase(),
        "grantedAt": instant(standing.granted_at),
    })
}

pub(crate) fn disclosure(disclosure: &Disclosure) -> Value {
    json!({
        "disclosureId": disclosure.id.to_string(),
        "sessionId": disclosure.session_id.as_ref().map(|s| &s.0),
        "replyId": disclosure.reply_id.map(|r| r.to_string()),
        "connector": disclosure.connector,
        "tool": disclosure.tool,
        "arguments": disclosure.arguments,
        "destination": disclosure.destination,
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

/// A refusal for memory as the contract's MemoryShortfall (ADR 0052).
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
        "truncated": m.truncated, "inInbox": m.in_inbox, "archived": m.archived,
    })
}

pub(super) fn mail_verdict(v: &MailVerdict) -> Value {
    json!({
        "spamOrPhishing": v.spam_or_phishing, "assistantInstructions": v.assistant_instructions,
        "auth": v.auth.name(), "authDomain": v.auth_domain, "reason": v.reason,
    })
}

pub(super) fn mail_draft(d: &MailDraft) -> Value {
    json!({ "body": d.body, "keptUntil": instant(d.kept_until) })
}

pub(super) fn mail_assist(s: &StoredAssist) -> Value {
    json!({
        "summary": s.summary,
        "verdict": s.verdict.as_ref().map(mail_verdict),
        "draft": s.draft.as_ref().map(mail_draft),
        "proposal": s.proposal.as_ref().map(mail_proposal),
        "summaryFailure": s.summary_failure.as_ref().map(mail_assist_failure),
        "verdictFailure": s.verdict_failure.as_ref().map(mail_assist_failure),
    })
}

fn mail_assist_failure(f: &MailAssistFailure) -> Value {
    json!({ "cause": f.cause.name().to_uppercase(), "tries": f.tries, "failedAt": instant(f.last_failed_at) })
}

pub(super) fn mail_proposal(p: &MailProposal) -> Value {
    json!({ "act": p.act.name().to_uppercase(), "reason": p.reason })
}

/// A button act and its state: what is sent, and the choices offered for it (ADR 0066).
pub(super) fn mail_act(status: &str, r: &MailActRequest) -> Value {
    json!({
        "status": status,
        "connector": r.connector,
        "tool": r.tool,
        "arguments": r.arguments,
        "offered": r.offered.iter().map(|c| c.name()).collect::<Vec<_>>(),
        "alwaysWithheld": r.always_withheld.map(|w| match w {
            AlwaysWithheld::Flagged => "FLAGGED",
            AlwaysWithheld::Unchecked => "UNCHECKED",
        }),
    })
}

#[derive(Deserialize)]
pub(super) struct MailActAnswerDto {
    pub choice: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct DraftRevisionDto {
    pub current: Option<String>,
    pub instruction: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct MailDraftBodyDto {
    pub body: String,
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
        "unreachable": view.unreachable,
    })
}

/// The values of a HarnessSettings body, by their key in `config.toml`. Any part of it may be left out or null.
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
            Value::Null => {}
            Value::Array(_) => return Err(refused("must be a value")),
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

/// The contract's TranscriptionView (ADR 0068).
pub(super) fn transcription(view: &TranscriptionView) -> Value {
    let status = &view.status;
    let (server, server_model) = match &status.server {
        _ if !status.configured => ("unconfigured", None),
        SpeechServerState::Stopped => ("stopped", None),
        SpeechServerState::Loading { model } => ("loading", Some(model.clone())),
        SpeechServerState::Running { model } => ("running", Some(model.clone())),
        SpeechServerState::Elsewhere => ("elsewhere", None),
    };
    let install = match &status.install {
        InstallState::Idle => json!({ "state": "idle" }),
        InstallState::Program => json!({ "state": "program" }),
        InstallState::Model { model, done, total } => {
            json!({ "state": "model", "model": model, "doneBytes": done, "totalBytes": total })
        }
        InstallState::Failed(problem) => json!({ "state": "failed", "problem": problem }),
    };
    json!({
        "enabled": view.settings.enabled,
        "model": view.settings.model,
        "idleMinutes": view.settings.idle_minutes,
        "program": status.program,
        "installer": status.installer,
        "models": SPEECH_MODELS.iter().map(|model| json!({
            "name": model.name,
            "label": model.label,
            "bytes": model.bytes,
            "note": model.note,
            "installed": status.installed.iter().any(|name| name == model.name),
        })).collect::<Vec<_>>(),
        "server": server,
        "serverModel": server_model,
        "install": install,
    })
}

/// The Vault the user chooses (ADR 0037). A blank `path` turns the Vault off.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct VaultChoiceDto {
    pub path: String,
    #[serde(default)]
    pub writable_folder: Option<String>,
}

/// The token the user enters for an Extension (ADR 0051). No Debug: nothing prints it.
#[derive(Deserialize)]
pub(super) struct TokenDto {
    pub token: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SyncSettingsDto {
    pub keep_all: bool,
    #[serde(default)]
    pub project_ids: Vec<String>,
    pub interval_minutes: u32,
    #[serde(default)]
    pub unkept: Option<String>,
}

impl SyncSettingsDto {
    /// The answer for the Tasks of a project no longer kept: Ok(None) when absent, Err for a word that is neither.
    pub(super) fn unkept(&self) -> Result<Option<Unkept>, ()> {
        match self.unkept.as_deref() {
            None => Ok(None),
            Some("keep") => Ok(Some(Unkept::Keep)),
            Some("remove") => Ok(Some(Unkept::Remove)),
            Some(_) => Err(()),
        }
    }

    pub(super) fn kept(&self) -> Kept {
        if self.keep_all { Kept::All } else { Kept::Some(self.project_ids.clone()) }
    }
}

pub(super) fn sync(view: &SyncView) -> Value {
    let projects: Vec<Value> = view
        .projects
        .iter()
        .map(|p| json!({ "projectId": p.id, "name": p.name, "chosen": view.settings.kept.holds(&p.id) }))
        .collect();
    json!({
        "id": view.extension.id,
        "name": view.extension.name,
        "tokenSet": view.token_set,
        "connected": view.settings.connected_at.is_some(),
        "changesApproved": view.settings.approves_changes().is_some(),
        "syncedAt": view.status.synced_at.map(instant),
        "problem": view.status.problem,
        "deletesWaiting": view.status.deletes_waiting,
        "intervalMinutes": view.settings.interval_minutes,
        "keepAll": view.settings.kept == Kept::All,
        "keptIds": match &view.settings.kept { Kept::All => Vec::new(), Kept::Some(ids) => ids.clone() },
        "running": view.status.running,
        "projects": projects,
    })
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

fn upper(name: &str) -> String {
    name.to_uppercase()
}

pub(super) fn round(r: &Round) -> Value {
    json!({
        "id": r.id.to_string(),
        "startedAt": instant(r.started_at),
        "endedAt": instant(r.ended_at),
        "outcome": upper(r.outcome.name()),
        "notes": r.notes,
        "tasks": r.tasks,
        "events": r.events,
        "mails": r.mails,
        "model": r.model,
    })
}

fn brief(b: &RoundBrief, current: bool) -> Value {
    json!({
        "writtenAt": instant(b.written_at),
        "text": b.text,
        "fromMail": b.from_mail,
        "current": current,
    })
}

pub(super) fn round_status(status: &RoundStatus) -> Value {
    json!({
        "enabled": status.enabled,
        "last": status.last.as_ref().map(round),
        "nextDueAt": status.next_due_at.map(instant),
        "quiet": status.quiet,
        "brief": status.brief.as_ref().map(|b| brief(b, status.brief_current)),
    })
}

pub(super) fn round_run(run: &RoundRun) -> Value {
    match run {
        RoundRun::Ran(r) => json!({ "ran": true, "round": round(r), "skipped": null }),
        RoundRun::Skipped(skip) => json!({ "ran": false, "round": null, "skipped": skip.name() }),
    }
}

/// One Mode as the client sends it (ADR 0043).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ModeDto {
    pub id: String,
    pub name: String,
    pub symbol: String,
    #[serde(default)]
    pub description: String,
    pub command: String,
    pub prompt: String,
    #[serde(default)]
    pub retired: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ModeCatalogDto {
    pub modes: Vec<ModeDto>,
    pub session_default: String,
    pub voice_note_default: String,
}

impl ModeCatalogDto {
    pub fn into_catalog(self) -> pa_domain::modes::ModeCatalog {
        pa_domain::modes::ModeCatalog {
            modes: self
                .modes
                .into_iter()
                .map(|m| pa_domain::modes::ModeDefinition {
                    id: ModeId(m.id),
                    name: m.name,
                    symbol: m.symbol,
                    description: m.description,
                    command: m.command,
                    prompt: m.prompt,
                    retired: m.retired,
                })
                .collect(),
            session_default: ModeId(self.session_default),
            voice_note_default: ModeId(self.voice_note_default),
        }
    }
}

/// The catalog with, for a built-in Mode, what it comes with, so the client can reset it.
pub(super) fn mode_catalog(catalog: &pa_domain::modes::ModeCatalog) -> Value {
    let modes: Vec<Value> = catalog
        .modes
        .iter()
        .map(|mode| {
            let defaults = mode.built_in().map(|built_in| {
                let d = built_in.definition();
                json!({
                    "name": d.name,
                    "symbol": d.symbol,
                    "description": d.description,
                    "command": d.command,
                    "prompt": d.prompt,
                })
            });
            json!({
                "id": mode.id.0,
                "name": mode.name,
                "symbol": mode.symbol,
                "description": mode.description,
                "command": mode.command,
                "prompt": mode.prompt,
                "retired": mode.retired,
                "builtIn": defaults,
            })
        })
        .collect();
    json!({
        "modes": modes,
        "sessionDefault": catalog.session_default.0,
        "voiceNoteDefault": catalog.voice_note_default.0,
    })
}
