//! The wire types of `session.ws`.

use std::collections::HashMap;

use chrono::{DateTime, SecondsFormat, Utc};
use pa_application::harness::{Applies, Harness, Kind, SPECS, spec_of};
use pa_application::port::inbound::{
    AlwaysWithheld, DelegationProgress, DelegationsView, HarnessView, InboxReport, MailAccount,
    MailActRequest, MailDraft, MailLabel, MailMessage, MailSearch, MattersView, ModelHealth, NotebookReading,
    RelatedPages, RelatedReason, RelationListing, RoundRun, RoundStatus, SendMessages, SessionListItem,
    SessionView, StoredAssist, SyncView, TranscriptionView, VaultSource, VaultView,
};
use pa_application::port::outbound::{
    DownloadableModels, HubLogin, InstallState, MatterSweep, MemoryShortfall, ModelDownload, ModelOnDisk,
    ServedModels, SpeechServerState,
};
use pa_application::transcription::SPEECH_MODELS;
use pa_contract::Wire;
use pa_contract::model as wire;
use pa_contract::model::erase_facts_request::EraseFactsRequest;
use pa_contract::model::harness_settings::HarnessSettings;
use pa_contract::model::mode_catalog_input::ModeCatalogInput;
use pa_contract::model::retry_request::RetryRequest;
use pa_contract::model::sync_settings::SyncSettings;
use pa_domain::attachment::Attachment;
use pa_domain::connector::{
    ApprovalChoice, ApprovalOrigin, ApprovalStatus, Disclosure, LinkKind, PendingApproval, StandingApproval,
    ToolKind,
};
use pa_domain::delegation::{Agent, Delegation, DelegationState, StepKind};
use pa_domain::egress::{BlockedCall, BlockedKind};
use pa_domain::mail::{
    AuthResult, InboxRowClosed, InboxRowState, MailAssistFailure, MailFailureCause, MailProposal,
    MailRunOutcome, MailVerdict, ProposedAct,
};
use pa_domain::matter::{ItemKind, Matter, MatterAct, MatterState};
use pa_domain::model::{
    AttachmentId, ClientGroupRef, Fact, FactId, Message, MessageId, ModeId, Provenance, Relation, SessionId,
    UserMessage,
};
use pa_domain::notebook::PageKind;
use pa_domain::round::{Round, RoundOutcome, Skip};
use pa_domain::tasks::{Kept, Project, Subtask, Task, Unkept};
use serde_json::{Map, Value};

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

/// The Facts the user confirmed in the client (ADR 0013): the ids, or the description of the Problem that refuses them.
pub(super) fn fact_ids(request: &EraseFactsRequest) -> Result<Vec<FactId>, String> {
    request
        .fact_ids
        .iter()
        .enumerate()
        .map(|(i, id)| id.parse().map(FactId).map_err(|_| format!("factIds[{i}]")))
        .collect()
}

/// A Fact as the erase confirmation shows it. `validTo` is set on a superseded Fact.
pub(super) fn erasable_fact(fact: &Fact) -> wire::erasable_fact::ErasableFact {
    use wire::provenance::Provenance as WireProvenance;
    wire::erasable_fact::ErasableFact {
        fact_id: fact.id.to_string(),
        statement: fact.statement.clone(),
        provenance: match fact.provenance {
            Provenance::Asserted => WireProvenance::ASSERTED,
            Provenance::Inferred => WireProvenance::INFERRED,
            Provenance::Confirmed => WireProvenance::CONFIRMED,
        },
        valid_from: wire_instant(fact.valid_from),
        valid_to: fact.valid_to.map(wire_instant),
    }
}

pub(super) fn relation(relation: &Relation) -> wire::renamed_relation::RenamedRelation {
    wire::renamed_relation::RenamedRelation {
        relation_id: relation.id.to_string(),
        name: relation.name.clone(),
    }
}

pub(super) fn project(project: &Project) -> wire::project::Project {
    wire::project::Project {
        project_id: project.id.to_string(),
        title: project.title.clone(),
        description: project.description.clone(),
        archived: project.archived,
        linked: project.link.as_ref().map(|l| l.connector.clone()),
    }
}

pub(super) fn task(task: &Task) -> wire::task::Task {
    wire::task::Task {
        task_id: task.id.to_string(),
        project_id: task.project.map(|id| id.to_string()),
        title: task.title.clone(),
        description: task.description.clone(),
        done: task.done,
        due: task.due.map(|day| day.to_string()),
        linked: task.link.as_ref().map(|l| l.connector.clone()),
        pending: task.waiting(),
        deleting: task.link.as_ref().is_some_and(|l| l.deleting),
        notice: wire_notice(task.link.as_ref()),
        repeats: task.repeats.clone(),
        replaced: wire_replaced(task.link.as_ref()),
    }
}

pub(super) fn subtask(subtask: &Subtask) -> wire::subtask::Subtask {
    wire::subtask::Subtask {
        subtask_id: subtask.id.to_string(),
        task_id: subtask.task.to_string(),
        title: subtask.title.clone(),
        description: subtask.description.clone(),
        done: subtask.done,
        due: subtask.due.map(|day| day.to_string()),
        linked: subtask.link.as_ref().map(|l| l.connector.clone()),
        pending: subtask.waiting(),
        deleting: subtask.link.as_ref().is_some_and(|l| l.deleting),
        notice: wire_notice(subtask.link.as_ref()),
        repeats: subtask.repeats.clone(),
        replaced: wire_replaced(subtask.link.as_ref()),
        below: subtask.below.iter().map(ToString::to_string).collect(),
    }
}

fn wire_notice(link: Option<&pa_domain::tasks::Link>) -> Option<wire::delete_notice::DeleteNotice> {
    use pa_domain::tasks::Notice;
    use wire::delete_notice::DeleteNotice as WireNotice;
    link?.notice.map(|notice| match notice {
        Notice::DeleteFailed => WireNotice::DeleteFailed,
        Notice::ChangedAtConnector => WireNotice::ChangedAtConnector,
    })
}

fn wire_replaced(link: Option<&pa_domain::tasks::Link>) -> Option<wire::replaced_fields::ReplacedFields> {
    let replaced = link.map(|l| &l.replaced).filter(|r| !r.is_empty())?;
    Some(wire::replaced_fields::ReplacedFields {
        title: replaced.title.clone(),
        description: replaced.description.clone(),
        due: replaced.due.map(|due| due.map(|day| day.to_string()).unwrap_or_default()),
    })
}

/// A Relation as the client lists it (ADR 0033). `facts` counts the Facts about it that are not links.
pub(super) fn relation_listing(listing: &RelationListing) -> wire::relation_summary::RelationSummary {
    wire::relation_summary::RelationSummary {
        relation_id: listing.relation.id.to_string(),
        name: listing.relation.name.clone(),
        facts: listing.facts as i64,
        links: listing
            .links
            .iter()
            .map(|link| wire::relation_link::RelationLink {
                fact_id: link.fact.id.to_string(),
                statement: link.fact.statement.clone(),
                relation_id: link.other.id.to_string(),
                name: link.other.name.clone(),
            })
            .collect(),
        addresses: listing.addresses.clone(),
        mail_query: listing.mail_query.clone(),
    }
}

fn page_kind(kind: PageKind) -> wire::notebook_page_kind::NotebookPageKind {
    use wire::notebook_page_kind::NotebookPageKind;
    match kind {
        PageKind::About => NotebookPageKind::About,
        PageKind::Thread => NotebookPageKind::Thread,
        PageKind::Lexicon => NotebookPageKind::Lexicon,
        PageKind::Relation => NotebookPageKind::Relation,
    }
}

pub(super) fn notebook(reading: &NotebookReading) -> wire::notebook::Notebook {
    wire::notebook::Notebook {
        markdown: reading.markdown.clone(),
        pages: reading
            .pages
            .iter()
            .map(|page| wire::notebook_page::NotebookPage {
                title: page.title.clone(),
                kind: page_kind(page.kind),
                markdown: page.markdown.clone(),
                mail_query: page.mail_query.clone(),
            })
            .collect(),
    }
}

pub(super) fn related_pages(related: &RelatedPages) -> wire::related_pages::RelatedPages {
    use wire::related_reason::RelatedReason as WireReason;
    wire::related_pages::RelatedPages {
        pages: related
            .pages
            .iter()
            .map(|page| wire::related_page::RelatedPage {
                title: page.title.clone(),
                kind: page_kind(page.kind),
                reason: match page.reason {
                    RelatedReason::Sender => WireReason::SENDER,
                    RelatedReason::Topic => WireReason::TOPIC,
                },
            })
            .collect(),
        sender: wire::mail_sender::MailSender {
            address: related.sender.address.clone(),
            relation_id: related.sender.relation.as_ref().map(|r| r.id.to_string()),
            name: related.sender.relation.as_ref().map(|r| r.name.clone()),
            unconfirmed: related.sender.unconfirmed,
        },
    }
}

/// The command of a batch, or the code and description of the Problem that refuses it. `messageId` is minted by the
/// client and is the idempotency key; `authoredAt` is capture time on the device.
pub(super) fn send_messages(
    batch: wire::send_messages::SendMessages,
) -> Result<SendMessages, (&'static str, String)> {
    let invalid: Vec<String> = batch
        .messages
        .iter()
        .enumerate()
        .flat_map(|(i, m)| {
            let message = (!m.message_id.validate()).then(|| format!("messages[{i}].messageId"));
            let attachments = m
                .attachments
                .iter()
                .flatten()
                .enumerate()
                .filter(|(_, a)| !a.attachment_id.validate())
                .map(move |(j, _)| format!("messages[{i}].attachments[{j}].attachmentId"));
            message.into_iter().chain(attachments)
        })
        .collect();
    if !invalid.is_empty() {
        return Err(("invalid-fields", invalid.join(", ")));
    }
    let mut attached = HashMap::new();
    let messages = batch
        .messages
        .into_iter()
        .map(|m| {
            let authored_at = DateTime::parse_from_rfc3339(&m.authored_at.value)
                .map_err(|e| ("invalid-authored-at", e.to_string()))?
                .with_timezone(&Utc);
            let id = m.message_id.value.parse().map_err(|_| ("invalid-fields", "messageId".to_string()))?;
            let ids: Vec<AttachmentId> = m
                .attachments
                .iter()
                .flatten()
                .map(|a| a.attachment_id.value.parse().map(AttachmentId))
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
        session_id: batch.session_id.map(|id| SessionId(id.value)),
        client_group_ref: batch.client_group_ref.map(|r| ClientGroupRef(r.value)),
        messages,
    })
}

pub(crate) fn instant(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}

pub(super) fn session(view: &SessionView) -> wire::session::Session {
    let session = &view.session;
    wire::session::Session {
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
    }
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
            role: wire::user_role::UserRole::USER,
            message_id: wire_message_id(&m.id),
            authored_at: wire_instant(m.authored_at),
            text: m.text.clone(),
            mode: Some(m.mode.0.clone()),
            attachments: Some(m.attachments.iter().map(attachment).collect()),
            interrupted: Some(view.session.interrupted.contains(&m.id)),
        }),
        Message::Exchange(_) => return None,
        Message::Assistant(m) => {
            wire::message::Message::AssistantMessage(wire::assistant_message::AssistantMessage {
                role: wire::assistant_role::AssistantRole::ASSISTANT,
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
pub(super) fn attachment(a: &Attachment) -> wire::attachment::Attachment {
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

pub(super) fn session_summary(listed: &SessionListItem) -> wire::session_summary::SessionSummary {
    wire::session_summary::SessionSummary {
        session_id: wire::session_id::SessionId { value: listed.id.0.clone() },
        opened_at: wire_instant(listed.opened_at),
        closed_at: listed.closed_at.map(wire_instant),
        thread: listed.thread.clone(),
        title: listed.title.clone(),
        last_activity_at: wire_instant(listed.last_activity_at),
    }
}

pub(super) fn approval_choice(choice: wire::approval_choice::ApprovalChoice) -> ApprovalChoice {
    use wire::approval_choice::ApprovalChoice as Wire;
    match choice {
        Wire::ONCE => ApprovalChoice::Once,
        Wire::SESSION => ApprovalChoice::Session,
        Wire::ALWAYS => ApprovalChoice::Always,
        Wire::DENY => ApprovalChoice::Deny,
    }
}

/// What the user is asked to approve: the exact arguments the Connector receives, keys sorted, to be shown in full.
pub(crate) fn approval_request(approval: &PendingApproval) -> wire::approval_request::ApprovalRequest {
    use wire::approval_choice::ApprovalChoice as WireChoice;
    use wire::approval_id::ApprovalId;
    use wire::tool_kind::ToolKind as WireKind;
    wire::approval_request::ApprovalRequest {
        approval_id: ApprovalId { value: approval.id.to_string() },
        group: ApprovalId { value: approval.group.to_string() },
        session_id: wire::session_id::SessionId { value: approval.session_id.0.clone() },
        connector: approval.connector.clone(),
        tool: approval.tool.clone(),
        kind: match approval.kind {
            ToolKind::Lookup => WireKind::LOOKUP,
            ToolKind::OutwardAct => WireKind::OUTWARDACT,
        },
        arguments: approval.call.arguments.clone(),
        diff: approval.diff.clone(),
        offered: ApprovalChoice::ALL
            .iter()
            .filter(|c| approval.offered.contains(c))
            .map(|c| match c {
                ApprovalChoice::Once => WireChoice::ONCE,
                ApprovalChoice::Session => WireChoice::SESSION,
                ApprovalChoice::Always => WireChoice::ALWAYS,
                ApprovalChoice::Deny => WireChoice::DENY,
            })
            .collect(),
        requested_at: wire_instant(approval.requested_at),
    }
}

/// The recorded answer. `choice` is absent for a withdrawn request.
pub(super) fn approval_decision(approval: &PendingApproval) -> wire::approval_decision::ApprovalDecision {
    use wire::approval_choice::ApprovalChoice as WireChoice;
    use wire::approval_status::ApprovalStatus as WireStatus;
    wire::approval_decision::ApprovalDecision {
        approval_id: wire::approval_id::ApprovalId { value: approval.id.to_string() },
        status: match approval.status {
            ApprovalStatus::Pending => WireStatus::PENDING,
            ApprovalStatus::Allowed => WireStatus::ALLOWED,
            ApprovalStatus::Denied => WireStatus::DENIED,
            ApprovalStatus::Withdrawn => WireStatus::WITHDRAWN,
        },
        choice: approval.choice.map(|c| match c {
            ApprovalChoice::Once => WireChoice::ONCE,
            ApprovalChoice::Session => WireChoice::SESSION,
            ApprovalChoice::Always => WireChoice::ALWAYS,
            ApprovalChoice::Deny => WireChoice::DENY,
        }),
        reason: approval.reason.clone(),
    }
}

pub(super) fn standing_approval(standing: &StandingApproval) -> wire::standing_approval::StandingApproval {
    use wire::approval_origin::ApprovalOrigin as WireOrigin;
    wire::standing_approval::StandingApproval {
        standing_id: wire::approval_id::ApprovalId { value: standing.id.to_string() },
        connector: standing.connector.clone(),
        tool: standing.tool.clone(),
        origin: match standing.origin {
            ApprovalOrigin::Model => WireOrigin::MODEL,
            ApprovalOrigin::Button => WireOrigin::BUTTON,
        },
        granted_at: wire_instant(standing.granted_at),
    }
}

pub(crate) fn disclosure(disclosure: &Disclosure) -> wire::disclosure::Disclosure {
    use wire::approval_choice::ApprovalChoice as WireChoice;
    wire::disclosure::Disclosure {
        disclosure_id: disclosure.id.to_string(),
        session_id: disclosure
            .session_id
            .as_ref()
            .map(|s| wire::session_id::SessionId { value: s.0.clone() }),
        reply_id: disclosure.reply_id.map(|r| wire::message_id::MessageId { value: r.to_string() }),
        connector: disclosure.connector.clone(),
        tool: disclosure.tool.clone(),
        arguments: disclosure.arguments.clone(),
        destination: disclosure.destination.clone(),
        approval_id: wire::approval_id::ApprovalId { value: disclosure.approval_id.to_string() },
        choice: match disclosure.choice {
            ApprovalChoice::Once => WireChoice::ONCE,
            ApprovalChoice::Session => WireChoice::SESSION,
            ApprovalChoice::Always => WireChoice::ALWAYS,
            ApprovalChoice::Deny => WireChoice::DENY,
        },
        disclosed_at: wire_instant(disclosure.disclosed_at),
    }
}

pub(super) fn blocked_call(call: &BlockedCall) -> wire::blocked_call::BlockedCall {
    use wire::blocked_kind::BlockedKind as WireKind;
    wire::blocked_call::BlockedCall {
        kind: match call.kind {
            BlockedKind::Tool => WireKind::TOOL,
            BlockedKind::Host => WireKind::HOST,
        },
        target: call.target.clone(),
        arguments: call.arguments.clone(),
        session_id: call.session_id.as_ref().map(|s| wire::session_id::SessionId { value: s.0.clone() }),
        blocked_at: wire_instant(call.blocked_at),
    }
}

pub(super) fn model_list(models: &ServedModels) -> wire::model_list::ModelList {
    wire::model_list::ModelList { current: models.current.clone(), available: models.available.clone() }
}

fn hub_login(login: &HubLogin) -> wire::hub_login::HubLogin {
    use wire::hub_login_state::HubLoginState as State;
    let of = |state| wire::hub_login::HubLogin { state, url: None, code: None, problem: None };
    match login {
        HubLogin::LoggedOut { problem } => {
            wire::hub_login::HubLogin { problem: problem.clone(), ..of(State::LOGGEDOUT) }
        }
        HubLogin::Waiting { url, code } => wire::hub_login::HubLogin {
            url: Some(url.clone()),
            code: Some(code.clone()),
            ..of(State::WAITING)
        },
        HubLogin::LoggedIn => of(State::LOGGEDIN),
    }
}

pub(super) fn downloadable_models(
    list: &DownloadableModels,
) -> wire::downloadable_models::DownloadableModels {
    use wire::model_on_disk::ModelOnDisk as Wire;
    let download = |model: &str, done: u64, total: u64, problem: Option<&String>| {
        Some(wire::model_download::ModelDownload {
            model: model.into(),
            done_bytes: done as i64,
            total_bytes: total as i64,
            problem: problem.cloned(),
        })
    };
    wire::downloadable_models::DownloadableModels {
        models: list
            .models
            .iter()
            .map(|(model, on_disk)| wire::downloadable_model::DownloadableModel {
                name: model.name.clone(),
                size: model.size.clone(),
                note: model.note.clone(),
                fits: model.fits.clone(),
                on_disk: match on_disk {
                    ModelOnDisk::Absent => Wire::ABSENT,
                    ModelOnDisk::Partial => Wire::PARTIAL,
                    ModelOnDisk::Unmanaged => Wire::UNMANAGED,
                    ModelOnDisk::Ready => Wire::READY,
                },
            })
            .collect(),
        download: match &list.download {
            ModelDownload::Idle => None,
            ModelDownload::Running { model, done, total } => download(model, *done, *total, None),
            ModelDownload::Failed { model, problem } => download(model, 0, 0, Some(problem)),
        },
        login: hub_login(&list.login),
    }
}

/// A refusal for memory as the contract's MemoryShortfall (ADR 0052).
pub(crate) fn memory_shortfall(shortfall: &MemoryShortfall) -> wire::memory_shortfall::MemoryShortfall {
    wire::memory_shortfall::MemoryShortfall {
        model: shortfall.model.clone(),
        model_gb: shortfall.model_gb,
        ceiling_gb: shortfall.ceiling_gb,
        fits: shortfall.fits.clone(),
        size_unknown: shortfall.size_unknown.clone(),
        at: wire_instant(shortfall.at),
    }
}

pub(super) fn model_health(health: &ModelHealth) -> wire::model_health::ModelHealth {
    wire::model_health::ModelHealth {
        shortfall: health.shortfall.as_ref().map(memory_shortfall),
        waiting: health.waiting as i64,
    }
}

/// The Events of the Calendars (ADR 0077), in `zone`. `configured` stays for an installed `pa-tui` that is older than the
/// backend.
pub(super) fn listed_calendar(
    events: &[pa_application::port::outbound::ListedEvent],
    zone: chrono_tz::Tz,
) -> wire::calendar::Calendar {
    wire::calendar::Calendar {
        configured: true,
        events: events.iter().map(|e| calendar_event(e, zone)).collect(),
    }
}

pub(super) fn calendar_event(
    listed: &pa_application::port::outbound::ListedEvent,
    zone: chrono_tz::Tz,
) -> wire::calendar_event::CalendarEvent {
    let event = &listed.event;
    wire::calendar_event::CalendarEvent {
        id: listed.id.clone(),
        calendar_id: listed.calendar_id.clone(),
        title: event.title.clone(),
        start: wire::instant::Instant {
            value: event.start.with_timezone(&zone).to_rfc3339_opts(SecondsFormat::Secs, false),
        },
        end: wire::instant::Instant {
            value: event.end.with_timezone(&zone).to_rfc3339_opts(SecondsFormat::Secs, false),
        },
        all_day: event.all_day,
        location: event.location.clone(),
        notes: Some(listed.notes.clone()).filter(|n| !n.is_empty()),
        writable: listed.writable,
        attendees: Some(listed.attendees.clone()).filter(|a| !a.is_empty()),
    }
}

pub(super) fn calendar_info(
    calendar: &pa_application::port::outbound::StoredCalendar,
) -> wire::calendar_info::CalendarInfo {
    wire::calendar_info::CalendarInfo {
        id: calendar.id.clone(),
        name: calendar.name.clone(),
        colour: calendar.colour.clone(),
        assistant_reads: calendar.assistant_reads,
        extension: calendar.link.as_ref().map(|(extension, _)| extension.clone()),
        writable: calendar.writable && calendar.link.is_none(),
    }
}

pub(super) fn mail_account(account: MailAccount) -> wire::mail_account::MailAccount {
    wire::mail_account::MailAccount {
        id: account.id,
        name: account.name,
        address: account.address,
        labels: account.labels,
        archive: account.archive,
        spam: account.spam,
    }
}

pub(super) fn mail_labels(configured: bool, labels: &[MailLabel]) -> wire::mail_labels::MailLabels {
    wire::mail_labels::MailLabels {
        configured,
        labels: labels
            .iter()
            .map(|l| wire::mail_label::MailLabel {
                id: l.id.clone(),
                name: l.name.clone(),
                kind: l.kind.clone(),
            })
            .collect(),
    }
}

pub(super) fn mail_list(configured: bool, found: &MailSearch) -> wire::mail_list::MailList {
    wire::mail_list::MailList {
        configured,
        messages: found
            .messages
            .iter()
            .map(|m| wire::mail_summary::MailSummary {
                id: m.id.clone(),
                from: m.from.clone(),
                subject: m.subject.clone(),
                date: m.date.clone(),
                snippet: m.snippet.clone(),
            })
            .collect(),
        next: found.next.clone(),
        capped: found.capped,
    }
}

pub(super) fn mail_message(m: &MailMessage) -> wire::mail_message::MailMessage {
    wire::mail_message::MailMessage {
        id: m.id.clone(),
        account: pa_domain::mail::account_of(&m.id).to_string(),
        from: m.from.clone(),
        to: m.to.clone(),
        subject: m.subject.clone(),
        date: m.date.clone(),
        body: m.body.clone(),
        truncated: m.truncated,
        in_inbox: m.in_inbox,
        archived: m.archived,
        in_spam: m.in_spam,
    }
}

fn mail_auth(auth: AuthResult) -> wire::mail_auth::MailAuth {
    use wire::mail_auth::MailAuth;
    match auth {
        AuthResult::Pass => MailAuth::Pass,
        AuthResult::Fail => MailAuth::Fail,
        AuthResult::Missing => MailAuth::Missing,
    }
}

pub(super) fn mail_verdict(v: &MailVerdict) -> wire::mail_verdict_view::MailVerdictView {
    wire::mail_verdict_view::MailVerdictView {
        spam_or_phishing: v.spam_or_phishing,
        assistant_instructions: v.assistant_instructions,
        auth: mail_auth(v.auth),
        auth_domain: v.auth_domain.clone(),
        reason: v.reason.clone(),
    }
}

pub(super) fn mail_assist(s: &StoredAssist) -> wire::mail_assist::MailAssist {
    wire::mail_assist::MailAssist {
        summary: s.summary.clone(),
        verdict: s.verdict.as_ref().map(mail_verdict),
        draft: s.draft.as_ref().map(mail_draft),
        proposal: s.proposal.as_ref().map(mail_proposal),
        summary_failure: s.summary_failure.as_ref().map(wire_mail_assist_failure),
        verdict_failure: s.verdict_failure.as_ref().map(wire_mail_assist_failure),
    }
}

pub(super) fn mail_draft(d: &MailDraft) -> wire::mail_draft::MailDraft {
    wire::mail_draft::MailDraft { body: d.body.clone(), kept_until: wire_instant(d.kept_until) }
}

fn wire_mail_assist_failure(f: &MailAssistFailure) -> wire::mail_assist_failure::MailAssistFailure {
    use wire::mail_assist_failure_cause::MailAssistFailureCause as WireCause;
    wire::mail_assist_failure::MailAssistFailure {
        cause: match f.cause {
            MailFailureCause::Mailbox => WireCause::MAILBOX,
            MailFailureCause::Model => WireCause::MODEL,
            MailFailureCause::NoRoom => WireCause::NOROOM,
        },
        tries: f.tries as i64,
        failed_at: wire_instant(f.last_failed_at),
    }
}

pub(super) fn mail_proposal(p: &MailProposal) -> wire::mail_proposal::MailProposal {
    use wire::mail_proposal_act::MailProposalAct as WireAct;
    wire::mail_proposal::MailProposal {
        act: match p.act {
            ProposedAct::Archive => WireAct::ARCHIVE,
            ProposedAct::Reply => WireAct::REPLY,
            ProposedAct::Task => WireAct::TASK,
            ProposedAct::Keep => WireAct::KEEP,
            ProposedAct::WaitingFor => WireAct::WAITINGFOR,
            ProposedAct::Unsubscribe => WireAct::UNSUBSCRIBE,
            ProposedAct::Inform => WireAct::INFORM,
        },
        reason: p.reason.clone(),
        title: p.title.clone(),
        due: p.due.map(|day| day.to_string()),
        link: p.link.clone(),
        draft: p.draft.clone(),
        note: p.note.clone(),
        text: p.text.clone(),
    }
}

pub(super) fn mail_run_report(r: &InboxReport) -> wire::mail_run_report::MailRunReport {
    use wire::mail_assist_failure_cause::MailAssistFailureCause as WireCause;
    use wire::mail_proposal_act::MailProposalAct as WireAct;
    use wire::mail_run_outcome::MailRunOutcome as WireOutcome;
    use wire::mail_run_row_closed::MailRunRowClosed as WireClosed;
    use wire::mail_run_row_state::MailRunRowState as WireState;
    wire::mail_run_report::MailRunReport {
        id: r.run.id,
        started_at: wire_instant(r.run.started_at),
        ended_at: r.run.ended_at.map(wire_instant),
        outcome: r.run.outcome.map(|o| match o {
            MailRunOutcome::Done => WireOutcome::DONE,
            MailRunOutcome::Stopped => WireOutcome::STOPPED,
            MailRunOutcome::Refused => WireOutcome::REFUSED,
            MailRunOutcome::MailboxError => WireOutcome::MAILBOXERROR,
            MailRunOutcome::Failed => WireOutcome::FAILED,
        }),
        summary: r.run.summary.clone(),
        older_not_read: r.run.older_not_read,
        open: r.open as i64,
        running: r.running,
        rows: r
            .rows
            .iter()
            .map(|row| wire::mail_run_row::MailRunRow {
                mail_id: row.mail_id.clone(),
                run_id: row.run_id,
                from: row.from.clone(),
                subject: row.subject.clone(),
                date: row.date.clone(),
                found: row.found,
                state: match row.state {
                    InboxRowState::Proposed => WireState::PROPOSED,
                    InboxRowState::Instructing => WireState::INSTRUCTING,
                    InboxRowState::NoVerdict => WireState::NOVERDICT,
                    InboxRowState::NoProposal => WireState::NOPROPOSAL,
                },
                proposals: row.proposals.iter().map(mail_proposal).collect(),
                applied: row
                    .applied
                    .iter()
                    .map(|act| match act {
                        ProposedAct::Archive => WireAct::ARCHIVE,
                        ProposedAct::Reply => WireAct::REPLY,
                        ProposedAct::Task => WireAct::TASK,
                        ProposedAct::Keep => WireAct::KEEP,
                        ProposedAct::WaitingFor => WireAct::WAITINGFOR,
                        ProposedAct::Unsubscribe => WireAct::UNSUBSCRIBE,
                        ProposedAct::Inform => WireAct::INFORM,
                    })
                    .collect(),
                spam: row.spam,
                failure: row.failure.map(|cause| match cause {
                    MailFailureCause::Mailbox => WireCause::MAILBOX,
                    MailFailureCause::Model => WireCause::MODEL,
                    MailFailureCause::NoRoom => WireCause::NOROOM,
                }),
                closed: row.closed_as.map(|c| match c {
                    InboxRowClosed::Archived => WireClosed::ARCHIVED,
                    InboxRowClosed::Kept => WireClosed::KEPT,
                    InboxRowClosed::Skipped => WireClosed::SKIPPED,
                    InboxRowClosed::Applied => WireClosed::APPLIED,
                    InboxRowClosed::Spam => WireClosed::SPAM,
                    InboxRowClosed::Gone => WireClosed::GONE,
                }),
                inform_note: row.inform_note.clone(),
            })
            .collect(),
    }
}

/// A button act and its state: what is sent, and the choices offered for it (ADR 0066).
pub(super) fn mail_act(
    status: wire::mail_act_status::MailActStatus,
    r: &MailActRequest,
) -> wire::mail_act_outcome::MailActOutcome {
    use wire::always_withheld::AlwaysWithheld as WireWithheld;
    use wire::approval_choice::ApprovalChoice as WireChoice;
    wire::mail_act_outcome::MailActOutcome {
        status,
        connector: r.connector.clone(),
        tool: r.tool.clone(),
        arguments: r.arguments.clone(),
        offered: r
            .offered
            .iter()
            .map(|c| match c {
                ApprovalChoice::Once => WireChoice::ONCE,
                ApprovalChoice::Session => WireChoice::SESSION,
                ApprovalChoice::Always => WireChoice::ALWAYS,
                ApprovalChoice::Deny => WireChoice::DENY,
            })
            .collect(),
        always_withheld: r.always_withheld.map(|w| match w {
            AlwaysWithheld::Flagged => WireWithheld::FLAGGED,
            AlwaysWithheld::Unchecked => WireWithheld::UNCHECKED,
            AlwaysWithheld::Never => WireWithheld::NEVER,
        }),
    }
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

/// The contract's HarnessSettings: the keys of `config.toml` nested as there, in camelCase, each value typed. Built as
/// JSON by key, as the keys come from the specs of the harness, and read into the generated type.
fn harness_settings(harness: &Harness) -> HarnessSettings {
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
    serde_json::from_value(Value::Object(root)).expect("every harness key is a field of HarnessSettings")
}

pub(super) fn harness_view(view: &HarnessView) -> wire::harness_view::HarnessView {
    wire::harness_view::HarnessView {
        settings: harness_settings(&view.saved),
        defaults: harness_settings(&view.defaults),
        overridden: view.overridden.iter().map(ToString::to_string).collect(),
        restart_pending: view.restart_pending.iter().map(ToString::to_string).collect(),
        at_restart: SPECS
            .iter()
            .filter(|spec| spec.applies == Applies::AtRestart)
            .map(|spec| spec.key.to_string())
            .collect(),
        fixed: view
            .fixed
            .iter()
            .map(|(key, value)| wire::fixed_setting::FixedSetting {
                key: key.to_string(),
                value: value.clone(),
            })
            .collect(),
        secrets: view
            .secrets
            .iter()
            .map(|secret| wire::secret_status::SecretStatus {
                name: secret.name.clone(),
                source: secret.source.clone(),
                set: secret.set,
            })
            .collect(),
        unreachable: view.unreachable.clone(),
    }
}

/// The values of a HarnessSettings body, by their key in `config.toml`. What is left out or null is not among them.
pub(super) fn harness_values(body: &HarnessSettings) -> Vec<(String, String)> {
    fn walk(prefix: &str, value: &Value, out: &mut Vec<(String, String)>) {
        match value {
            Value::Object(fields) => {
                for (name, field) in fields {
                    let key =
                        if prefix.is_empty() { snake(name) } else { format!("{prefix}.{}", snake(name)) };
                    walk(&key, field, out);
                }
            }
            Value::Bool(b) => out.push((prefix.to_string(), b.to_string())),
            Value::Number(n) => out.push((prefix.to_string(), n.to_string())),
            Value::String(text) => out.push((prefix.to_string(), text.clone())),
            Value::Null | Value::Array(_) => {}
        }
    }
    let mut out = Vec::new();
    walk("", &Wire::value(body), &mut out);
    out
}

/// The contract's TranscriptionView (ADR 0068).
pub(super) fn transcription(view: &TranscriptionView) -> wire::transcription_view::TranscriptionView {
    use wire::speech_install_state::SpeechInstallState;
    use wire::speech_server_status::SpeechServerStatus;
    let status = &view.status;
    let (server, server_model) = match &status.server {
        _ if !status.configured => (SpeechServerStatus::Unconfigured, None),
        SpeechServerState::Stopped => (SpeechServerStatus::Stopped, None),
        SpeechServerState::Loading { model } => (SpeechServerStatus::Loading, Some(model.clone())),
        SpeechServerState::Running { model } => (SpeechServerStatus::Running, Some(model.clone())),
        SpeechServerState::Elsewhere => (SpeechServerStatus::Elsewhere, None),
    };
    let install = |state| wire::speech_install::SpeechInstall {
        state,
        model: None,
        done_bytes: None,
        total_bytes: None,
        problem: None,
    };
    wire::transcription_view::TranscriptionView {
        enabled: view.settings.enabled,
        model: view.settings.model.clone(),
        idle_minutes: view.settings.idle_minutes.into(),
        program: status.program.clone(),
        installer: status.installer.clone(),
        models: SPEECH_MODELS
            .iter()
            .map(|model| wire::speech_model_view::SpeechModelView {
                name: model.name.to_string(),
                label: model.label.to_string(),
                bytes: model.bytes as i64,
                note: model.note.to_string(),
                installed: status.installed.iter().any(|name| name == model.name),
            })
            .collect(),
        server,
        server_model,
        install: match &status.install {
            InstallState::Idle => install(SpeechInstallState::Idle),
            InstallState::Program => install(SpeechInstallState::Program),
            InstallState::Model { model, done, total } => wire::speech_install::SpeechInstall {
                model: Some(model.clone()),
                done_bytes: Some(*done as i64),
                total_bytes: Some(*total as i64),
                ..install(SpeechInstallState::Model)
            },
            InstallState::Failed(problem) => wire::speech_install::SpeechInstall {
                problem: Some(problem.clone()),
                ..install(SpeechInstallState::Failed)
            },
        },
    }
}

/// The answer for the Tasks of a project no longer kept.
pub(super) fn unkept(settings: &SyncSettings) -> Option<Unkept> {
    use wire::unkept_tasks::UnkeptTasks;
    settings.unkept.as_ref().map(|answer| match answer {
        UnkeptTasks::Keep => Unkept::Keep,
        UnkeptTasks::Remove => Unkept::Remove,
    })
}

pub(super) fn kept(settings: SyncSettings) -> Kept {
    if settings.keep_all { Kept::All } else { Kept::Some(settings.project_ids.unwrap_or_default()) }
}

pub(super) fn sync(view: &SyncView) -> wire::sync_view::SyncView {
    wire::sync_view::SyncView {
        id: view.extension.id.clone(),
        name: view.extension.name.clone(),
        shared: view.extension.shared,
        token_set: view.token_set,
        needs_account: !view.account.is_empty(),
        connected: view.settings.connected_at.is_some(),
        changes_approved: view.settings.approves_changes().is_some(),
        synced_at: view.status.synced_at.map(wire_instant),
        problem: view.status.problem.clone(),
        deletes_waiting: view.status.deletes_waiting as i64,
        interval_minutes: view.settings.interval_minutes as i64,
        keep_all: view.settings.kept == Kept::All,
        kept_ids: match &view.settings.kept {
            Kept::All => Vec::new(),
            Kept::Some(ids) => ids.clone(),
        },
        running: view.status.running,
        projects: view
            .projects
            .iter()
            .map(|p| wire::sync_project::SyncProject {
                project_id: p.id.clone(),
                name: p.name.clone(),
                chosen: view.settings.kept.holds(&p.id),
            })
            .collect(),
    }
}

pub(super) fn vault(view: &VaultView) -> wire::vault_setting::VaultSetting {
    use wire::vault_source::VaultSource as WireSource;
    wire::vault_setting::VaultSetting {
        path: view.path.clone(),
        writable_folder: view.writable_folder.clone(),
        source: match view.source {
            VaultSource::Saved => WireSource::SAVED,
            VaultSource::Configuration => WireSource::CONFIGURATION,
            VaultSource::None => WireSource::NONE,
        },
        available: view.available,
    }
}

fn wire_round(r: &Round) -> wire::round::Round {
    use wire::round_outcome::RoundOutcome as WireOutcome;
    wire::round::Round {
        id: r.id.to_string(),
        started_at: wire_instant(r.started_at),
        ended_at: wire_instant(r.ended_at),
        outcome: match r.outcome {
            RoundOutcome::Briefed => WireOutcome::BRIEFED,
            RoundOutcome::Nothing => WireOutcome::NOTHING,
            RoundOutcome::Unchanged => WireOutcome::UNCHANGED,
            RoundOutcome::Yielded => WireOutcome::YIELDED,
            RoundOutcome::Expired => WireOutcome::EXPIRED,
            RoundOutcome::Failed => WireOutcome::FAILED,
        },
        notes: r.notes as i64,
        tasks: r.tasks as i64,
        events: r.events as i64,
        mails: r.mails as i64,
        model: r.model.clone(),
    }
}

pub(super) fn delegations(view: &DelegationsView) -> wire::delegations::Delegations {
    wire::delegations::Delegations {
        enabled: view.on,
        agents: view
            .agents
            .iter()
            .map(|agent| wire::delegation_agent::DelegationAgent {
                id: agent.id().into(),
                name: agent.name().into(),
            })
            .collect(),
        folders: view.folders.clone(),
        delegations: view.delegations.iter().map(delegation).collect(),
    }
}

pub(super) fn progress(progress: DelegationProgress) -> wire::delegation_progress::DelegationProgress {
    use wire::delegation_step_kind::DelegationStepKind as Kind;
    wire::delegation_progress::DelegationProgress {
        steps: progress
            .steps
            .into_iter()
            .map(|step| wire::delegation_step::DelegationStep {
                at: wire_instant(step.at),
                kind: match step.kind {
                    StepKind::Said => Kind::SAID,
                    StepKind::Did => Kind::DID,
                },
                text: step.text,
            })
            .collect(),
        resume: progress.resume,
    }
}

pub(super) fn delegation(delegation: &Delegation) -> wire::delegation::Delegation {
    use wire::delegation_state::DelegationState as State;
    wire::delegation::Delegation {
        id: delegation.id.to_string(),
        session_id: delegation
            .session_id
            .as_ref()
            .map(|id| wire::session_id::SessionId { value: id.0.clone() }),
        source: delegation.source.clone(),
        agent: delegation.agent.map(|agent: Agent| agent.id().into()),
        folder: delegation.folder.clone(),
        brief: delegation.brief.clone(),
        state: match delegation.state {
            DelegationState::Draft => State::DRAFT,
            DelegationState::Waiting => State::WAITING,
            DelegationState::Working => State::WORKING,
            DelegationState::Finished => State::FINISHED,
            DelegationState::Failed => State::FAILED,
            DelegationState::Stopped => State::STOPPED,
            DelegationState::Interrupted => State::INTERRUPTED,
        },
        branch: delegation.branch.clone(),
        changes: delegation.changes.clone(),
        result: delegation.result.clone(),
        created_at: wire_instant(delegation.created_at),
        started_at: delegation.started_at.map(wire_instant),
        ended_at: delegation.ended_at.map(wire_instant),
    }
}

pub(super) fn round_status(status: &RoundStatus) -> wire::round_status::RoundStatus {
    wire::round_status::RoundStatus {
        enabled: status.enabled,
        last: status.last.as_ref().map(wire_round),
        next_due_at: status.next_due_at.map(wire_instant),
        quiet: status.quiet,
        brief: status.brief.as_ref().map(|b| wire::round_brief::RoundBrief {
            written_at: wire_instant(b.written_at),
            text: b.text.clone(),
            from_mail: b.from_mail,
            current: status.brief_current,
        }),
    }
}

pub(super) fn round_run(run: &RoundRun) -> wire::round_run_result::RoundRunResult {
    match run {
        RoundRun::Ran(r) => {
            wire::round_run_result::RoundRunResult { ran: true, round: Some(wire_round(r)), skipped: None }
        }
        RoundRun::Skipped(skip) => wire::round_run_result::RoundRunResult {
            ran: false,
            round: None,
            skipped: Some(skip.name().to_string()),
        },
    }
}

pub(super) fn matters(view: &MattersView) -> wire::matter_list::MatterList {
    wire::matter_list::MatterList {
        on: view.on,
        matters: view.matters.iter().map(matter).collect(),
        last: view.last.as_ref().map(matter_sweep),
    }
}

pub(super) fn matter(matter: &Matter) -> wire::matter::Matter {
    use wire::matter_act::MatterAct as Act;
    use wire::matter_source_kind::MatterSourceKind as Kind;
    use wire::matter_state::MatterState as State;
    let position = |index: usize| index as i64;
    wire::matter::Matter {
        id: matter.id.to_string(),
        title: matter.title.clone(),
        context: matter.context.clone(),
        sources: matter
            .sources
            .iter()
            .map(|source| wire::matter_source::MatterSource {
                kind: match source.kind {
                    ItemKind::Task => Kind::TASK,
                    ItemKind::Note => Kind::NOTE,
                    ItemKind::Event => Kind::EVENT,
                    ItemKind::Mail => Kind::MAIL,
                    ItemKind::Source => Kind::SOURCE,
                },
                label: source.label.clone(),
                target: source.target.clone(),
            })
            .collect(),
        waiting_for: matter.waiting_for.clone(),
        options: matter
            .options
            .iter()
            .map(|option| wire::matter_option::MatterOption {
                label: option.label.clone(),
                consequence: option.consequence.clone(),
                act: match option.act {
                    MatterAct::None => Act::NONE,
                    MatterAct::CreateTask => Act::CREATETASK,
                    MatterAct::CompleteTask => Act::COMPLETETASK,
                    MatterAct::PostponeTask(_) => Act::POSTPONETASK,
                    MatterAct::WriteMessage => Act::WRITEMESSAGE,
                    MatterAct::PlanEvent => Act::PLANEVENT,
                },
                days: option.act.days(),
            })
            .collect(),
        recommended: matter.recommended.map(position),
        reason: matter.reason.clone(),
        due: matter.due.map(|day| day.to_string()),
        state: match matter.state {
            MatterState::Open => State::OPEN,
            MatterState::Answered => State::ANSWERED,
            MatterState::Dismissed => State::DISMISSED,
            MatterState::Settled => State::SETTLED,
        },
        opened_at: wire_instant(matter.opened_at),
        closed_at: matter.closed_at.map(wire_instant),
        answer_option: matter.answer.as_ref().and_then(|answer| answer.option).map(position),
        answer_text: matter.answer.as_ref().and_then(|answer| answer.text.clone()),
        answer_message: matter.answer.as_ref().and_then(|answer| answer.message.clone()),
        outcome: matter.outcome.clone(),
    }
}

fn matter_sweep(sweep: &MatterSweep) -> wire::matter_sweep::MatterSweep {
    wire::matter_sweep::MatterSweep {
        at: wire_instant(sweep.at),
        outcome: sweep.outcome.name().into(),
        read: sweep.read as i64,
        raised: sweep.raised as i64,
    }
}

pub(super) fn matter_sweep_result(
    run: &std::result::Result<MatterSweep, Skip>,
) -> wire::matter_sweep_result::MatterSweepResult {
    wire::matter_sweep_result::MatterSweepResult {
        ran: run.is_ok(),
        sweep: run.as_ref().ok().map(matter_sweep),
        skipped: run.as_ref().err().map(|skip| skip.name().into()),
    }
}

/// The Modes as the client sends them (ADR 0043).
pub(super) fn into_mode_catalog(input: ModeCatalogInput) -> pa_domain::modes::ModeCatalog {
    pa_domain::modes::ModeCatalog {
        modes: input
            .modes
            .into_iter()
            .map(|m| pa_domain::modes::ModeDefinition {
                id: ModeId(m.id),
                name: m.name,
                symbol: m.symbol,
                description: m.description.unwrap_or_default(),
                command: m.command,
                prompt: m.prompt,
                retired: m.retired.unwrap_or_default(),
            })
            .collect(),
        session_default: ModeId(input.session_default),
        voice_note_default: ModeId(input.voice_note_default),
    }
}

/// The catalog with, for a built-in Mode, what it comes with, so the client can reset it.
pub(super) fn mode_catalog(
    catalog: &pa_domain::modes::ModeCatalog,
    prompt_limit: usize,
) -> wire::mode_catalog::ModeCatalog {
    wire::mode_catalog::ModeCatalog {
        modes: catalog
            .modes
            .iter()
            .map(|mode| wire::mode_definition::ModeDefinition {
                id: mode.id.0.clone(),
                name: mode.name.clone(),
                symbol: mode.symbol.clone(),
                description: mode.description.clone(),
                command: mode.command.clone(),
                prompt: mode.prompt.clone(),
                retired: mode.retired,
                built_in: mode.built_in().map(|built_in| {
                    let d = built_in.definition();
                    wire::built_in_mode::BuiltInMode {
                        name: d.name,
                        symbol: d.symbol,
                        description: d.description,
                        command: d.command,
                        prompt: d.prompt,
                    }
                }),
            })
            .collect(),
        session_default: catalog.session_default.0.clone(),
        voice_note_default: catalog.voice_note_default.0.clone(),
        prompt_limit: prompt_limit as i64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wire_names_a_page_kind_and_a_sender_check_as_the_domain_does() {
        for kind in [PageKind::About, PageKind::Thread, PageKind::Lexicon, PageKind::Relation] {
            assert_eq!(page_kind(kind).to_string(), kind.label());
        }
        for auth in [AuthResult::Pass, AuthResult::Fail, AuthResult::Missing] {
            assert_eq!(mail_auth(auth).to_string(), auth.name());
        }
    }
}
