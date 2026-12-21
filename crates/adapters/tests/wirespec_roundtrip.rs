//! The wire JSON this backend really sends and accepts, read into the types Wirespec 0.24.0 generates for Rust and
//! written back (docs/research/wirespec-rust-mismatches-2026-11.md). The samples in `fixtures/wire/samples.json` were
//! captured from the `http_api` harness with `PA_WIRE_CAPTURE`. Each table pins what a generated type does to the
//! wire today: a table that stops matching means the emitter, the contract or the backend changed.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use chrono::Utc;
use pa_adapters::inbound::{Inbound, ReplyStreamHub, http};
use pa_application::port::outbound::{MemoryShortfall, ReplyFailure, ReplyStats, ReplyStreams};
use pa_application::service::{Ports, Services};
use pa_application::settings::Settings;
use pa_application::testing::Fakes;
use pa_contract::model::*;
use pa_domain::model::{AssistantMessage as Reply, AttachmentId, MessageId, SessionId};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use topcoat::router::{Body, Router};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    /// The wire leaves the field out; the generated type writes it back as null.
    NullForAbsent,
    /// The wire has the field; the generated type drops it.
    Lost,
    /// The generated type writes a value the wire did not have.
    Changed,
    /// The generated type does not read the wire at all.
    Refused,
}

type Findings = BTreeSet<String>;

fn compare(path: &str, wire: &Value, back: &Value, out: &mut BTreeSet<(Kind, String)>) {
    match (wire, back) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, value) in a {
                match b.get(key) {
                    Some(other) => compare(&format!("{path}.{key}"), value, other, out),
                    None => {
                        out.insert((Kind::Lost, format!("{path}.{key}")));
                    }
                }
            }
            for (key, value) in b.iter().filter(|(key, _)| !a.contains_key(*key)) {
                let kind = if value.is_null() { Kind::NullForAbsent } else { Kind::Changed };
                out.insert((kind, format!("{path}.{key}")));
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (x, y) in a.iter().zip(b) {
                compare(&format!("{path}[]"), x, y, out);
            }
        }
        // JSON has one number type: 3 and 3.0 are the same number to every reader of this wire.
        (Value::Number(a), Value::Number(b)) if a.as_f64() == b.as_f64() => {}
        _ if wire == back => {}
        _ => {
            out.insert((Kind::Changed, path.to_string()));
        }
    }
}

fn roundtrip<T: DeserializeOwned + Serialize>(wire: &Value) -> Findings {
    let mut out = BTreeSet::new();
    match serde_json::from_value::<T>(wire.clone()) {
        Ok(read) => compare("", wire, &serde_json::to_value(read).unwrap(), &mut out),
        Err(error) => {
            out.insert((Kind::Refused, error.to_string()));
        }
    }
    out.into_iter().map(|(kind, path)| format!("{kind:?} {path}")).collect()
}

macro_rules! generated {
    ($name:expr, $wire:expr; $($module:ident::$ty:ident),* $(,)?) => {
        match $name.strip_suffix("[]") {
            $(Some(stringify!($ty)) => roundtrip::<Vec<$module::$ty>>($wire),)*
            Some(other) => panic!("no generated type {other}"),
            None => match $name {
                $(stringify!($ty) => roundtrip::<$module::$ty>($wire),)*
                other => panic!("no generated type {other}"),
            },
        }
    };
}

/// The generated type a body of the contract names, such as `Task[]`, made to read and write `wire`.
fn through(name: &str, wire: &Value) -> Findings {
    generated!(name, wire;
        approval_answer::ApprovalAnswer, approval_decision::ApprovalDecision, approval_request::ApprovalRequest,
        assistant_message::AssistantMessage, assistant_name::AssistantName, attachment::Attachment,
        audit_export::AuditExport, blocked_call::BlockedCall, calendar::Calendar, calendar_draft::CalendarDraft,
        calendar_event::CalendarEvent, calendar_info::CalendarInfo, disclosure::Disclosure, event_draft::EventDraft,
        ics_calendar::IcsCalendar, ics_calendar_draft::IcsCalendarDraft,
        draft_revision::DraftRevision, draft_revision_request::DraftRevisionRequest, erasable_fact::ErasableFact,
        erase_everything_request::EraseEverythingRequest, erase_facts_request::EraseFactsRequest,
        erased_count::ErasedCount, erased_everything::ErasedEverything, erased_facts::ErasedFacts,
        find_facts_request::FindFactsRequest, harness_settings::HarnessSettings, harness_view::HarnessView,
        mail_act_answer::MailActAnswer, mail_act_outcome::MailActOutcome, mail_proposal::MailProposal,
        mail_assist::MailAssist, mail_draft::MailDraft, mail_draft_body::MailDraftBody, mail_labels::MailLabels,
        mail_list::MailList, mail_message::MailMessage, mail_run_apply_request::MailRunApplyRequest, mail_run_close_request::MailRunCloseRequest, mail_run_inform_request::MailRunInformRequest,
        mail_run_report::MailRunReport, mail_summary_text::MailSummaryText,
        mail_verdict_view::MailVerdictView, mode_catalog::ModeCatalog,
        mode_catalog_input::ModeCatalogInput, model_choice::ModelChoice,
        model_health::ModelHealth, model_list::ModelList, notebook::Notebook,
        open_session_request::OpenSessionRequest, position::Position, problem::Problem, project::Project,
        project_archived::ProjectArchived, project_draft::ProjectDraft, relation_name::RelationName,
        related_pages::RelatedPages, relation_summary::RelationSummary, renamed_relation::RenamedRelation,
        reply_event::ReplyEvent,
        retry_request::RetryRequest, round_run_result::RoundRunResult, round_status::RoundStatus,
        send_messages::SendMessages, send_messages_receipt::SendMessagesReceipt, session::Session,
        session_summary::SessionSummary, standing_approval::StandingApproval, subtask::Subtask,
        sync_settings::SyncSettings, sync_token::SyncToken, sync_view::SyncView, task::Task,
        task_change::TaskChange, task_done::TaskDone, task_draft::TaskDraft, task_project::TaskProject,
        transcript::Transcript, transcription_view::TranscriptionView, user_message::UserMessage,
        vault_choice::VaultChoice, vault_setting::VaultSetting, voice_note_receipt::VoiceNoteReceipt,
    )
}

/// What the samples of one side do, by the body type the contract names: each finding as `Kind path`.
fn sweep(side: &str) -> BTreeMap<String, Findings> {
    let all: Value = serde_json::from_str(include_str!("fixtures/wire/samples.json")).unwrap();
    let mut found: BTreeMap<String, Findings> = BTreeMap::new();
    for sample in all[side].as_array().unwrap() {
        let ty = sample["type"].as_str().unwrap();
        found.entry(ty.into()).or_default().extend(through(ty, &sample["json"]));
    }
    found
}

fn expected(table: &[(&str, &[&str])]) -> BTreeMap<String, Findings> {
    table.iter().map(|(ty, found)| (ty.to_string(), found.iter().map(|f| f.to_string()).collect())).collect()
}

/// Every response body the backend sent in the `http_api` suite, per contract type.
#[test]
fn every_captured_response_reads_and_writes_back_as_the_backend_sent_it_but_for_the_pinned_issues() {
    let clean: &[&str] = &[];
    let table: &[(&str, &[&str])] = &[
        ("ApprovalDecision", clean),
        ("ApprovalRequest[]", clean),
        ("AssistantName", clean),
        ("AuditExport", clean),
        ("BlockedCall[]", clean),
        ("Calendar", clean),
        ("CalendarEvent", clean),
        ("CalendarInfo", clean),
        ("CalendarInfo[]", clean),
        ("Disclosure", clean),
        ("Disclosure[]", clean),
        ("DraftRevision", clean),
        ("ErasableFact[]", clean),
        ("ErasedCount", clean),
        ("ErasedEverything", clean),
        ("ErasedFacts", clean),
        ("HarnessView", clean),
        ("IcsCalendar", clean),
        ("IcsCalendar[]", clean),
        ("MailActOutcome", clean),
        ("MailAssist", clean),
        ("MailDraft", clean),
        ("MailLabels", clean),
        ("MailList", clean),
        ("MailMessage", clean),
        ("MailProposal", clean),
        ("MailRunReport", clean),
        ("MailSummaryText", clean),
        ("MailVerdictView", clean),
        ("ModeCatalog", clean),
        ("ModelHealth", clean),
        ("ModelList", clean),
        ("Notebook", clean),
        ("Problem", clean),
        ("Project", clean),
        ("Project[]", clean),
        ("RelatedPages", clean),
        ("RelationSummary", clean),
        ("RelationSummary[]", clean),
        ("RenamedRelation", clean),
        ("RoundRunResult", clean),
        ("RoundStatus", clean),
        ("SendMessagesReceipt", clean),
        ("Session", clean),
        ("SessionSummary[]", clean),
        ("StandingApproval", clean),
        ("StandingApproval[]", clean),
        ("Subtask", clean),
        ("Subtask[]", clean),
        ("SyncView", clean),
        ("SyncView[]", clean),
        ("Task", clean),
        ("Task[]", clean),
        ("Transcript", clean),
        // Issue 2: the backend leaves the fields of another install state out.
        (
            "TranscriptionView",
            &[
                "NullForAbsent .install.doneBytes",
                "NullForAbsent .install.model",
                "NullForAbsent .install.problem",
                "NullForAbsent .install.totalBytes",
            ],
        ),
        ("VaultSetting", clean),
        ("VoiceNoteReceipt", clean),
    ];
    assert_eq!(sweep("responses"), expected(table));
}

/// Every request body the `http_api` suite sent and the backend took, per contract type. The suite writes them as the
/// TypeScript client does: an absent optional field is left out.
#[test]
fn every_captured_request_reads_into_the_generated_type_and_writes_back_with_null_for_what_it_left_out() {
    let clean: &[&str] = &[];
    let table: &[(&str, &[&str])] = &[
        ("ApprovalAnswer", &["NullForAbsent .reason"]),
        ("AssistantName", clean),
        ("CalendarDraft", &["NullForAbsent .assistantReads", "NullForAbsent .colour"]),
        ("DraftRevisionRequest", clean),
        ("EventDraft", &["NullForAbsent .location", "NullForAbsent .notes"]),
        ("IcsCalendarDraft", clean),
        ("EraseEverythingRequest", clean),
        ("EraseFactsRequest", clean),
        ("FindFactsRequest", clean),
        (
            "HarnessSettings",
            &[
                "NullForAbsent .approvals",
                "NullForAbsent .attachments",
                "NullForAbsent .calendar",
                "NullForAbsent .connectors",
                "NullForAbsent .context",
                "NullForAbsent .context.backstory",
                "NullForAbsent .context.calendar",
                "NullForAbsent .context.chunk",
                "NullForAbsent .context.connectorResult",
                "NullForAbsent .context.dropBlock",
                "NullForAbsent .context.framing",
                "NullForAbsent .context.minTurns",
                "NullForAbsent .context.parts.recalled",
                "NullForAbsent .context.parts.sessionState",
                "NullForAbsent .context.parts.threadSummaries",
                "NullForAbsent .context.preferences",
                "NullForAbsent .context.recall",
                "NullForAbsent .context.recalled",
                "NullForAbsent .context.reply",
                "NullForAbsent .context.sessionState",
                "NullForAbsent .context.thread",
                "NullForAbsent .context.vault",
                "NullForAbsent .context.window",
                "NullForAbsent .inference",
                "NullForAbsent .mailAssist",
                "NullForAbsent .mailInboxRun",
                "NullForAbsent .onboarding",
                "NullForAbsent .place",
                "NullForAbsent .rounds",
                "NullForAbsent .transcription",
                "NullForAbsent .transcription.enabled",
                "NullForAbsent .transcription.idleMinutes",
                "NullForAbsent .transcription.model",
                "NullForAbsent .vault",
            ],
        ),
        ("MailActAnswer", clean),
        ("MailDraftBody", clean),
        ("MailRunApplyRequest", clean),
        ("MailRunCloseRequest", clean),
        ("MailRunInformRequest", clean),
        // The suite sends the catalog back as it read it; SaveModes does not read builtIn.
        ("ModeCatalogInput", &["Lost .modes[].builtIn"]),
        ("ModelChoice", clean),
        ("OpenSessionRequest", clean),
        ("Position", clean),
        ("ProjectArchived", clean),
        ("ProjectDraft", clean),
        ("RelationName", clean),
        // The suite also sends a batch as older clients do: the whole UserMessage, which SendMessages reads only the
        // ids of.
        (
            "SendMessages",
            &[
                "Lost .messages[].attachments[].kind",
                "Lost .messages[].attachments[].mediaType",
                "Lost .messages[].attachments[].name",
                "Lost .messages[].attachments[].size",
                "Lost .messages[].interrupted",
                "Lost .messages[].role",
                "NullForAbsent .clientGroupRef",
                "NullForAbsent .messages[].attachments",
                "NullForAbsent .messages[].mode",
                "NullForAbsent .sessionId",
            ],
        ),
        ("SyncSettings", &["NullForAbsent .projectIds", "NullForAbsent .unkept"]),
        // The suite sends a field the backend ignores.
        ("SyncToken", &["Lost .extra"]),
        (
            "TaskChange",
            &[
                "NullForAbsent .base",
                "NullForAbsent .base.due",
                "NullForAbsent .description",
                "NullForAbsent .due",
            ],
        ),
        ("TaskDone", clean),
        ("TaskDraft", &["NullForAbsent .description", "NullForAbsent .due", "NullForAbsent .projectId"]),
        ("TaskProject", clean),
        ("VaultChoice", clean),
    ];
    assert_eq!(sweep("requests"), expected(table));
}

struct Api {
    router: Router,
}

fn api() -> Api {
    let fakes = Fakes::new();
    let streams = Arc::new(ReplyStreamHub::default());
    let ports = Ports { streams: streams.clone(), ..fakes.ports() };
    let services = Services::new(ports, Settings::default(), Arc::new(|text: &str| text.len() / 4)).unwrap();
    let router = http::routes(Router::builder()).with(Inbound::over(&services, streams)).build();
    Api { router }
}

impl Api {
    async fn send(&self, request: topcoat::router::request::Request) -> (u16, Value) {
        let response = self.router.handle(request).await;
        let status = response.status().as_u16();
        let bytes = topcoat::router::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into())),
        )
    }

    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let request = topcoat::router::request::Request::builder()
            .method(method)
            .uri(path)
            .body(body.map_or(Body::empty(), |b| Body::from(b.to_string())))
            .unwrap();
        self.send(request).await
    }

    async fn upload(&self, id: &str) -> (u16, Value) {
        let request = topcoat::router::request::Request::builder()
            .method("PUT")
            .uri(format!("/attachments/{id}"))
            .header("content-type", "image/png")
            .header("attachment-name", "cat.png")
            .body(Body::from(b"\x89PNG\r\n\x1a\n-pixels-".to_vec()))
            .unwrap();
        self.send(request).await
    }
}

#[tokio::test]
async fn an_upload_and_the_message_it_is_attached_to_read_and_write_back_as_sent() {
    let api = api();
    let id = AttachmentId::mint().to_string();
    let (status, attachment) = api.upload(&id).await;
    assert_eq!(status, 200, "{attachment}");
    assert_eq!(through("Attachment", &attachment), Findings::new());

    let message = json!({ "messageId": MessageId::mint().to_string(),
        "authoredAt": "2026-09-24T10:00:00+02:00", "text": "see", "attachments": [{ "attachmentId": id }] });
    let (status, receipt) = api.call("POST", "/messages", Some(json!({ "messages": [message] }))).await;
    assert_eq!(status, 200, "{receipt}");
    let (_, session) =
        api.call("GET", &format!("/sessions/{}", receipt["sessionId"].as_str().unwrap()), None).await;
    assert_eq!(session["messages"][0]["attachments"][0], attachment);
    assert_eq!(through("UserMessage", &session["messages"][0]), Findings::new());
}

/// The events the WebSocket at /sessions/{id}/stream sends, from the hub that writes them.
#[tokio::test]
async fn a_reply_event_writes_back_as_the_backend_wrote_it() {
    let hub = ReplyStreamHub::default();
    let session = SessionId("s".into());
    let answers = [MessageId::mint()];
    let stats =
        ReplyStats { prompt_tokens: 12, completion_tokens: 3, window: 16000, tokens_per_second: 41.5 };
    let mut subscription = hub.subscribe(&session);
    hub.delta(&session, &answers, "Hel", stats);
    let reply = Reply {
        id: MessageId::mint(),
        authored_at: Utc::now(),
        text: "Hello".into(),
        answers: answers.to_vec(),
        recalled: vec![],
    };
    hub.done(&session, &reply, stats);
    let shortfall = MemoryShortfall {
        model: "big".into(),
        model_gb: Some(18.0),
        ceiling_gb: None,
        fits: vec!["small".into()],
        size_unknown: vec![],
        at: Utc::now(),
    };
    hub.failed(&session, &answers, &ReplyFailure::OutOfMemory(shortfall));
    hub.failed(&session, &answers, &ReplyFailure::Other);

    let mut found = Findings::new();
    for _ in 0..4 {
        let event = serde_json::to_value(subscription.events.recv().await.unwrap()).unwrap();
        found.extend(through("ReplyEvent", &event));
    }

    assert_eq!(found, Findings::new());
}

/// Issue 1, worked around by variant order: `type Message = AssistantMessage | UserMessage`. `#[serde(untagged)]`
/// takes the first variant that reads, and a user Message lacks the `answers`, `recalled` and `links` a reply requires.
#[test]
fn issue_1_the_union_reads_each_message_as_its_own_variant_with_the_reply_first() {
    let reply = json!({ "role": "ASSISTANT", "messageId": "00000000-0000-4000-8000-000000000001",
        "authoredAt": "2026-09-24T08:00:00Z", "text": "ok",
        "answers": ["00000000-0000-4000-8000-000000000000"], "recalled": [], "links": [] });
    let user = json!({ "role": "USER", "messageId": "00000000-0000-4000-8000-000000000000",
        "authoredAt": "2026-09-24T07:59:00Z", "text": "hi", "mode": "SPARRING", "attachments": [],
        "interrupted": false });

    let read_reply: message::Message = serde_json::from_value(reply.clone()).unwrap();
    let read_user: message::Message = serde_json::from_value(user.clone()).unwrap();

    assert!(matches!(read_reply, message::Message::AssistantMessage(_)), "{read_reply:?}");
    assert!(matches!(read_user, message::Message::UserMessage(_)), "{read_user:?}");
    assert_eq!(serde_json::to_value(&read_reply).unwrap(), reply);
    assert_eq!(serde_json::to_value(&read_user).unwrap(), user);
}

/// Issue 2. `mode: String?` is `Option<String>` with no `skip_serializing_if`: None goes out as `"mode": null`.
#[test]
fn issue_2_an_absent_optional_field_is_written_as_null_not_left_out() {
    let wire = json!({ "current": "draft me" });

    let read: draft_revision_request::DraftRevisionRequest = serde_json::from_value(wire).unwrap();

    assert_eq!(serde_json::to_value(read).unwrap(), json!({ "current": "draft me", "instruction": null }));
}

/// Issue 3. `size: Integer` is `i64`: a size the backend holds as u64 needs a cast, and a negative one reads.
#[test]
fn issue_3_integer_is_a_signed_i64_so_a_negative_size_reads() {
    let wire = json!({ "attachmentId": "00000000-0000-4000-8000-000000000000", "name": "a", "mediaType": "image/png",
        "size": -1, "kind": "IMAGE" });

    let read: attachment::Attachment = serde_json::from_value(wire).unwrap();

    assert_eq!(read.size, -1_i64);
    assert!(
        serde_json::from_value::<attachment::Attachment>(json!({ "attachmentId": "x", "name": "a",
        "mediaType": "b", "size": u64::MAX, "kind": "FILE" }))
        .is_err()
    );
}

/// Issue 4. A refined type is `#[serde(transparent)]` over its String: the pattern is only checked by `validate()`.
#[test]
fn issue_4_a_refined_type_reads_a_value_its_pattern_refuses() {
    let read: message_id::MessageId = serde_json::from_value(json!("not-a-uuid")).unwrap();

    assert!(!read.validate());
}

/// Issue 5. An enum value the reader does not know fails the whole body, not the one field.
#[test]
fn issue_5_an_enum_value_the_reader_does_not_know_refuses_the_whole_body() {
    let wire = json!({ "id": "r", "startedAt": "2026-09-24T08:00:00Z", "endedAt": "2026-09-24T08:01:00Z",
        "outcome": "SNOOZED", "notes": 0, "tasks": 0, "events": 0, "mails": 0, "model": null });

    let error = serde_json::from_value::<round::Round>(wire).unwrap_err();

    assert!(error.to_string().contains("Unknown RoundOutcome: SNOOZED"), "{error}");
}
