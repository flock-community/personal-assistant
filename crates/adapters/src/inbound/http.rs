//! The JSON API the React client speaks (`session.ws`), and the reply stream over a WebSocket at
//! `/sessions/{id}/stream`.

mod dto;
mod features;

use chrono::NaiveDate;
pub(crate) use dto::{approval_request, disclosure, memory_shortfall};
use pa_application::harness::InvalidSetting;
use pa_application::harness::MAX_UPLOAD_MB;
use pa_application::port::inbound::{
    AddressChange, AnswerOutcome, ApplyOutcome, CalendarRefusal, ERASE_EVERYTHING_CONFIRMATION, EventInput,
    EverythingErasure, HarnessSave, InstallOutcome, Linked, MailAct, MailActOutcome, MailAssistError,
    MailAssistUnavailable, ProposedTask, Rename, RetryOutcome, RunRefusal, SendOutcome, SubjectErasure,
    SubtaskCreation, SyncChange, SyncView, TaskAssignment, TaskCreation, TaskEdit, TaskError, UndoOutcome,
    Upload, UploadOutcome, VaultChange, VaultRefusal, VoiceNote, VoiceNoteContent, VoiceNoteOutcome,
};
use pa_application::port::outbound::{InstallRefusal, ModelSwitch, TranscriptionError};
use pa_domain::attachment::SENT_TYPES;
use pa_domain::mail::{InboxRowClosed, ProposedAct};
use pa_domain::model::{
    ApprovalId, AttachmentId, DisclosureId, MessageId, ProjectId, RelationId, SessionId, SubtaskId, TaskId,
};
use pa_domain::tasks::Fields;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::broadcast::error::RecvError;
use topcoat::Result;
use topcoat::context::{Cx, app_context};
use topcoat::router::content::Json;
use topcoat::router::content::websocket::{Message as Frame, WebSocketUpgrade};
use topcoat::router::error::{BadRequestError, ContentTooLargeError};
use topcoat::router::request::{Bytes, FromRequest, headers};
use topcoat::router::response::{IntoResponse, Response};
use topcoat::router::{
    Body, BodyLimit, Layer, LayerFuture, Next, Path, RouterBuilder, StatusCode, path_param, route,
};

use super::Inbound;
use pa_contract::model::approval_answer::ApprovalAnswer;
use pa_contract::model::assistant_name::AssistantName;
use pa_contract::model::calendar_draft::CalendarDraft;
use pa_contract::model::draft_revision_request::DraftRevisionRequest;
use pa_contract::model::erase_everything_request::EraseEverythingRequest;
use pa_contract::model::erase_facts_request::EraseFactsRequest;
use pa_contract::model::event_draft::EventDraft;
use pa_contract::model::find_facts_request::FindFactsRequest;
use pa_contract::model::harness_settings::HarnessSettings;
use pa_contract::model::ics_calendar_draft::IcsCalendarDraft;
use pa_contract::model::mail_act_answer::MailActAnswer;
use pa_contract::model::mail_draft_body::MailDraftBody;
use pa_contract::model::mail_proposal_act::MailProposalAct;
use pa_contract::model::mail_run_apply_request::MailRunApplyRequest;
use pa_contract::model::mail_run_close::MailRunClose;
use pa_contract::model::mail_run_close_request::MailRunCloseRequest;
use pa_contract::model::mail_run_inform_request::MailRunInformRequest;
use pa_contract::model::mode_catalog_input::ModeCatalogInput;
use pa_contract::model::model_choice::ModelChoice;
use pa_contract::model::open_session_request::OpenSessionRequest;
use pa_contract::model::position::Position;
use pa_contract::model::project_archived::ProjectArchived;
use pa_contract::model::project_draft::ProjectDraft;
use pa_contract::model::relation_name::RelationName;
use pa_contract::model::retry_request::RetryRequest;
use pa_contract::model::send_messages::SendMessages;
use pa_contract::model::sync_settings::SyncSettings;
use pa_contract::model::sync_token::SyncToken;
use pa_contract::model::task_base::TaskBase;
use pa_contract::model::task_change::TaskChange;
use pa_contract::model::task_done::TaskDone;
use pa_contract::model::task_draft::TaskDraft;
use pa_contract::model::task_project::TaskProject;
use pa_contract::model::vault_choice::VaultChoice;

mod params {
    topcoat::router::path_param!(pub id);
    topcoat::router::path_param!(pub extension);
    topcoat::router::path_param!(pub key);
    topcoat::router::path_param!(pub action);
    topcoat::router::path_param!(pub name);
    topcoat::router::path_param!(pub address);
}

/// Registers the API's routes. The router's app context must hold an [`Inbound`].
pub fn routes(builder: RouterBuilder) -> RouterBuilder {
    builder
        .layer(Problems)
        .layer(BodyLimit::max(VOICE_NOTE_LIMIT).at("/voice-notes"))
        .layer(BodyLimit::max(VOICE_NOTE_LIMIT).at("/transcriptions"))
        .layer(BodyLimit::max(UPLOAD_LIMIT).at("/attachments"))
        .route(post_messages)
        .route(upload_attachment)
        .route(get_attachment)
        .route(post_voice_note)
        .route(open_session)
        .route(list_sessions)
        .route(get_session)
        .route(close_session)
        .route(remove_session_mail)
        .route(retry_reply)
        .route(cancel_reply)
        .route(get_notebook)
        .route(get_audit)
        .route(find_facts)
        .route(erase_facts)
        .route(list_relations)
        .route(relation_facts)
        .route(erase_relation)
        .route(rename_relation)
        .route(add_relation_address)
        .route(remove_relation_address)
        .route(list_projects)
        .route(create_project)
        .route(move_project)
        .route(edit_project)
        .route(archive_project)
        .route(delete_project)
        .route(list_all_tasks)
        .route(list_archived_tasks)
        .route(create_task)
        .route(move_task)
        .route(assign_task)
        .route(edit_task)
        .route(dismiss_replaced)
        .route(set_task_done)
        .route(delete_task)
        .route(list_subtasks)
        .route(create_subtask)
        .route(move_subtask)
        .route(edit_subtask)
        .route(dismiss_replaced_subtask)
        .route(set_subtask_done)
        .route(delete_subtask)
        .route(reply_stream)
        .route(get_assistant)
        .route(rename_assistant)
        .route(get_modes)
        .route(save_modes)
        .route(list_models)
        .route(switch_model)
        .route(model_health)
        .route(get_harness)
        .route(save_harness)
        .route(reset_harness)
        .route(get_transcription)
        .route(install_transcription)
        .route(remove_speech_model)
        .route(post_transcription)
        .route(get_calendar)
        .route(list_calendars)
        .route(create_calendar)
        .route(edit_calendar)
        .route(delete_calendar)
        .route(create_event)
        .route(edit_event)
        .route(delete_event)
        .route(list_ics_calendars)
        .route(add_ics_calendar)
        .route(remove_ics_calendar)
        .route(mail_labels)
        .route(list_mail)
        .route(list_mail_drafts)
        .route(get_mail)
        .route(related_mail_pages)
        .route(get_mail_assist)
        .route(summarize_mail)
        .route(check_mail)
        .route(revise_mail_draft)
        .route(save_mail_draft)
        .route(delete_mail_draft)
        .route(discuss_mail)
        .route(propose_mail_act)
        .route(archive_mail)
        .route(unarchive_mail)
        .route(report_spam)
        .route(unreport_spam)
        .route(inform_mail_run_row)
        .route(undo_inform_mail_run_row)
        .route(run_mail_inbox)
        .route(get_mail_run)
        .route(close_mail_run_row)
        .route(apply_mail_run_row)
        .route(undo_mail_run_row)
        .route(get_syncs)
        .route(connect_sync)
        .route(disconnect_sync)
        .route(save_sync_settings)
        .route(set_sync_token)
        .route(remove_sync_token)
        .route(run_sync)
        .route(features::get_features)
        .route(features::get_feature)
        .route(features::switch_feature)
        .route(features::save_feature_settings)
        .route(features::set_feature_secret)
        .route(features::remove_feature_secret)
        .route(features::run_feature_action)
        .route(features::get_feature_media)
        .route(get_vault)
        .route(choose_vault)
        .route(forget_vault)
        .route(get_rounds)
        .route(run_round)
        .route(answer_approval)
        .route(pending_approvals)
        .route(standing_approvals)
        .route(revoke_standing_approval)
        .route(list_disclosures)
        .route(erase_disclosure)
        .route(list_blocked_calls)
        .route(erase_blocked_calls)
        .route(erase_everything)
}

type JsonResponse = (StatusCode, Json<Value>);

/// A body the router refuses before a route answers, for not being the JSON the route reads or for its size, as the
/// contract's Problem instead of the router's plain text.
struct Problems;

impl Layer for Problems {
    fn path(&self) -> Option<&Path> {
        None
    }

    fn handle<'a>(&'a self, cx: &'a Cx, body: Body, next: Next<'a>) -> LayerFuture<'a> {
        Box::pin(async move {
            let error = match next.run(cx, body).await {
                Err(error) => error,
                answered => return answered,
            };
            if let Some(bad) = error.downcast_ref::<BadRequestError>() {
                let field = bad.path().unwrap_or(bad.description()).to_string();
                return problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(field)).into_response(cx);
            }
            if error.is::<ContentTooLargeError>() {
                return problem(StatusCode::PAYLOAD_TOO_LARGE, "too-large", None).into_response(cx);
            }
            Err(error)
        })
    }
}

/// A JSON request body whatever its `Content-Type`. The React client posts with fetch's default `text/plain`, which
/// the Kotlin backend accepted; a page of another origin is refused by `TrustedOrigins`, not by the media type.
struct JsonBody<T>(T);

impl<T: DeserializeOwned> FromRequest for JsonBody<T> {
    async fn from_request(cx: &Cx, body: Body) -> Result<Self> {
        read(&Bytes::from_request(cx, body).await?).map(Self)
    }
}

fn read<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    Json::from_bytes(bytes).map(|Json(value)| value)
}

fn ok(value: Value) -> JsonResponse {
    (StatusCode::OK, Json(value))
}

fn problem(status: StatusCode, code: &str, description: Option<String>) -> JsonResponse {
    (status, Json(json!({ "code": code, "description": description })))
}

fn inbound(cx: &Cx) -> &Inbound {
    app_context::<Inbound>(cx)
}

fn session_id(cx: &Cx) -> SessionId {
    SessionId(path_param::<params::Id>(cx).to_string())
}

/// The ack is a durable-write acknowledgement (ADR 0010); it does not wait for the reply (ADR 0011).
#[route(POST "/messages")]
async fn post_messages(cx: &Cx, JsonBody(body): JsonBody<SendMessages>) -> Result<JsonResponse> {
    let command = match dto::send_messages(body) {
        Ok(command) => command,
        Err((code, description)) => return Ok(problem(StatusCode::BAD_REQUEST, code, Some(description))),
    };
    Ok(match inbound(cx).sessions.send(command).await? {
        SendOutcome::Accepted { session_id, accepted } => ok(json!({
            "sessionId": session_id.0,
            "accepted": accepted.iter().map(ToString::to_string).collect::<Vec<_>>(),
        })),
        SendOutcome::ClosedSession(id) => {
            problem(StatusCode::BAD_REQUEST, "session-closed", Some(format!("Session {id} is closed")))
        }
        SendOutcome::UnknownSession(id) => {
            problem(StatusCode::BAD_REQUEST, "unknown-session", Some(format!("No session with id {id}")))
        }
        SendOutcome::InvalidAttachments(reason) => {
            problem(StatusCode::BAD_REQUEST, "invalid-attachments", Some(reason))
        }
    })
}

/// The largest upload the router buffers; the Harness Settings set the limit of each kind under it (ADR 0059).
const UPLOAD_LIMIT: usize = MAX_UPLOAD_MB as usize * 1024 * 1024;

fn attachment_id(cx: &Cx) -> Option<AttachmentId> {
    let id = path_param::<params::Id>(cx).to_string();
    dto::is_message_id(&id).then(|| id.parse().ok().map(AttachmentId)).flatten()
}

/// A file the user sends with a Message, uploaded before the Message (ADR 0059). The client mints the id; the body is
/// the file, `Content-Type` the type it declares and `Attachment-Name` the file name, percent-encoded UTF-8.
#[route(PUT "/attachments/{id}")]
async fn upload_attachment(cx: &Cx, body: Bytes) -> Result<JsonResponse> {
    let invalid = |field: &str| problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(field.to_string()));
    let Some(id) = attachment_id(cx) else { return Ok(invalid("id")) };
    let header = |name: &str| headers(cx).get(name).and_then(|value| value.to_str().ok()).map(str::trim);
    let name = dto::percent_decoded(header("attachment-name").unwrap_or_default());
    let media_type = header("content-type").unwrap_or_default().to_string();
    let upload = Upload { id, name, media_type, bytes: body.to_vec() };
    Ok(match inbound(cx).attachments.upload(upload).await? {
        UploadOutcome::Stored(attachment) => ok(dto::attachment(&attachment)),
        UploadOutcome::Empty => invalid("body"),
        UploadOutcome::TooLarge { limit } => problem(
            StatusCode::PAYLOAD_TOO_LARGE,
            "attachment-too-large",
            Some(format!("Files of this kind may be at most {} MiB", limit / (1024 * 1024))),
        ),
        UploadOutcome::NotTheDeclaredType => problem(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported-media-type",
            Some("The file is not an image or a video of a type the assistant sends".into()),
        ),
    })
}

#[route(GET "/attachments/{id}")]
async fn get_attachment(cx: &Cx) -> Result<Response> {
    let found = match attachment_id(cx) {
        Some(id) => inbound(cx).attachments.download(id)?,
        None => None,
    };
    let Some((attachment, bytes)) = found else {
        let (status, Json(body)) = problem(StatusCode::NOT_FOUND, "not-found", None);
        return Ok(Response::builder()
            .status(status)
            .header("Content-Type", "application/json")
            .body(Body::from(body.to_string()))?);
    };
    // Anything but an image or a video the assistant sends downloads, so a file the user attached never runs as a page
    // of the client's origin.
    let inline = SENT_TYPES.contains(&attachment.media_type.as_str());
    let disposition = if inline { "inline" } else { "attachment" };
    let media_type = if inline { attachment.media_type.as_str() } else { "application/octet-stream" };
    let total = bytes.len();
    let requested = headers(cx).get("range").and_then(|value| value.to_str().ok());
    // WebKit plays a video only from ranges, and asks for one before it plays.
    let (status, bytes, range) = match requested.map(|value| byte_range(value, total)) {
        None => (StatusCode::OK, bytes, None),
        Some(Some((start, end))) => (
            StatusCode::PARTIAL_CONTENT,
            bytes[start..=end].to_vec(),
            Some(format!("bytes {start}-{end}/{total}")),
        ),
        Some(None) => (StatusCode::RANGE_NOT_SATISFIABLE, Vec::new(), Some(format!("bytes */{total}"))),
    };
    let mut response = Response::builder().status(status).header("Accept-Ranges", "bytes");
    if let Some(range) = range {
        response = response.header("Content-Range", range);
    }
    Ok(response
        .header("Content-Type", media_type)
        .header(
            "Content-Disposition",
            format!("{disposition}; filename*=UTF-8''{}", dto::percent_encoded(&attachment.name)),
        )
        .header("X-Content-Type-Options", "nosniff")
        .header("Content-Security-Policy", "sandbox")
        .header("Cache-Control", "no-store")
        .body(Body::from(bytes))?)
}

/// The first and last byte of a single `bytes=` range within `total` bytes, or None when it cannot be served.
fn byte_range(header: &str, total: usize) -> Option<(usize, usize)> {
    let (start, end) = header.trim().strip_prefix("bytes=")?.split_once('-')?;
    let last = total.checked_sub(1)?;
    let (start, end) = match (start.trim(), end.trim()) {
        ("", suffix) => (total.saturating_sub(suffix.parse::<usize>().ok().filter(|n| *n > 0)?), last),
        (start, "") => (start.parse().ok()?, last),
        (start, end) => (start.parse().ok()?, end.parse::<usize>().ok()?.min(last)),
    };
    (start <= end).then_some((start, end))
}

/// The largest voice note the backend takes: about half an hour of 16 kHz mono 16-bit WAV. The phone stops a
/// recording before that.
const VOICE_NOTE_LIMIT: usize = 64 * 1024 * 1024;

/// A voice note from the phone (ADR 0056): a WAV body, with the capture id and the capture time in headers. The ack
/// follows the transcription and the durable write of the transcript as a Braindump Message; the audio is not
/// stored. A `text/plain` body is the transcript the phone made itself (ADR 0057), stored the same way. Anything but
/// a 200 tells the phone to keep the voice note.
#[route(POST "/voice-notes")]
async fn post_voice_note(cx: &Cx, body: Bytes) -> Result<JsonResponse> {
    let header = |name: &str| headers(cx).get(name).and_then(|value| value.to_str().ok()).map(str::trim);
    let invalid = |field: &str| problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(field.to_string()));
    let Some(message_id) =
        header("voice-note-id").filter(|id| dto::is_message_id(id)).and_then(|id| id.parse().ok())
    else {
        return Ok(invalid("Voice-Note-Id"));
    };
    let Some(authored_at) =
        header("voice-note-authored-at").and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
    else {
        return Ok(invalid("Voice-Note-Authored-At"));
    };
    if body.is_empty() {
        return Ok(invalid("body"));
    }
    let transcript = header("content-type")
        .and_then(|value| value.split(';').next())
        .is_some_and(|media| media.trim().eq_ignore_ascii_case("text/plain"));
    let content = if transcript {
        match String::from_utf8(body.to_vec()) {
            Ok(text) => VoiceNoteContent::Transcript(text),
            Err(_) => return Ok(invalid("body")),
        }
    } else {
        VoiceNoteContent::Audio(body.to_vec())
    };
    let note = VoiceNote {
        message_id: MessageId(message_id),
        authored_at: authored_at.with_timezone(&chrono::Utc),
        content,
    };
    let receipt = |session: Option<&SessionId>| {
        ok(json!({ "messageId": message_id.to_string(), "sessionId": session.map(|id| id.0.clone()) }))
    };
    Ok(match inbound(cx).voice_notes.receive(note).await? {
        VoiceNoteOutcome::Stored { session_id } => receipt(Some(&session_id)),
        VoiceNoteOutcome::Silent => receipt(None),
        VoiceNoteOutcome::Unavailable => problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "transcription-unavailable",
            Some("The transcription server did not answer. Send the voice note again later".into()),
        ),
        VoiceNoteOutcome::Off(why) => {
            problem(StatusCode::SERVICE_UNAVAILABLE, "transcription-off", Some(why))
        }
        VoiceNoteOutcome::Unreadable => problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "voice-note-unreadable",
            Some("The transcription server could not read the audio".into()),
        ),
    })
}

/// The user opens a Session (ADR 0011); `onboarding` asks for the Onboarding Session.
#[route(POST "/sessions")]
async fn open_session(cx: &Cx, JsonBody(body): JsonBody<OpenSessionRequest>) -> Result<JsonResponse> {
    Ok(ok(dto::session(&inbound(cx).sessions.open(body.onboarding).await?)))
}

#[route(GET "/sessions")]
async fn list_sessions(cx: &Cx) -> Result<JsonResponse> {
    let listed = inbound(cx).sessions.list().await?;
    Ok(ok(Value::Array(listed.iter().map(dto::session_summary).collect())))
}

#[route(GET "/sessions/{id}")]
async fn get_session(cx: &Cx) -> Result<JsonResponse> {
    Ok(match inbound(cx).sessions.get(&session_id(cx)).await? {
        Some(view) => ok(dto::session(&view)),
        None => problem(StatusCode::NOT_FOUND, "session-not-found", None),
    })
}

/// Only the user closes a Session (ADR 0011). Closing twice keeps the first close time.
#[route(POST "/sessions/{id}/close")]
async fn close_session(cx: &Cx) -> Result<JsonResponse> {
    Ok(match inbound(cx).sessions.close(&session_id(cx)).await? {
        Some(view) => ok(dto::session(&view)),
        None => problem(StatusCode::NOT_FOUND, "session-not-found", None),
    })
}

/// Blanks the mail attached to the Session (ADR 0058). Replies that quoted it stay.
#[route(DELETE "/sessions/{id}/mail")]
async fn remove_session_mail(cx: &Cx) -> Result<JsonResponse> {
    Ok(match inbound(cx).sessions.remove_mail(&session_id(cx)).await? {
        Some(view) => ok(dto::session(&view)),
        None => problem(StatusCode::NOT_FOUND, "mail-not-found", None),
    })
}

/// The user asks for a failed reply again (ADR 0052). Only the Messages still unanswered are answered; the reply
/// streams over the ReplyStream.
#[route(POST "/sessions/{id}/retry")]
async fn retry_reply(cx: &Cx, JsonBody(body): JsonBody<RetryRequest>) -> Result<JsonResponse> {
    let answers = match dto::retry_ids(&body) {
        Ok(answers) => answers,
        Err(field) => return Ok(problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(field))),
    };
    let id = session_id(cx);
    Ok(match inbound(cx).sessions.retry(&id, &answers).await? {
        RetryOutcome::Queued(queued) => ok(json!({
            "sessionId": id.0,
            "accepted": queued.iter().map(ToString::to_string).collect::<Vec<_>>(),
        })),
        RetryOutcome::UnknownSession => problem(StatusCode::NOT_FOUND, "session-not-found", None),
        RetryOutcome::ClosedSession => {
            problem(StatusCode::BAD_REQUEST, "session-closed", Some(format!("Session {id} is closed")))
        }
        RetryOutcome::NothingToRetry => problem(
            StatusCode::CONFLICT,
            "nothing-to-retry",
            Some("Those Messages are answered, wait on an Approval, or are not in the Session".into()),
        ),
    })
}

/// The user stops the reply being written in the Session. Nothing running is fine.
#[route(POST "/sessions/{id}/cancel")]
async fn cancel_reply(cx: &Cx) -> Result<StatusCode> {
    inbound(cx).sessions.cancel(&session_id(cx));
    Ok(StatusCode::NO_CONTENT)
}

#[route(GET "/notebook")]
async fn get_notebook(cx: &Cx) -> Result<JsonResponse> {
    Ok(ok(dto::notebook(&inbound(cx).notebook.read().await?)))
}

#[route(GET "/audit")]
async fn get_audit(cx: &Cx) -> Result<JsonResponse> {
    let pages = inbound(cx).sessions.audit().await?;
    Ok(ok(json!({
        "pages": pages.iter().map(|p| json!({ "path": p.path, "title": p.title, "markdown": p.markdown })).collect::<Vec<_>>(),
    })))
}

/// The find step of Erase (ADR 0013): destroys nothing. A POST, so the user's words stay out of the URL and its logs.
#[route(POST "/facts/find")]
async fn find_facts(cx: &Cx, JsonBody(body): JsonBody<FindFactsRequest>) -> Result<JsonResponse> {
    let found = inbound(cx).erase.find(&body.request).await?;
    Ok(ok(Value::Array(found.iter().map(dto::erasable_fact).collect())))
}

/// Erases the Facts the user confirmed in the client (ADR 0013). No model tool reaches this route.
#[route(POST "/facts/erase")]
async fn erase_facts(cx: &Cx, JsonBody(body): JsonBody<EraseFactsRequest>) -> Result<JsonResponse> {
    let ids = match dto::fact_ids(&body) {
        Ok(ids) => ids,
        Err(field) => return Ok(problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(field))),
    };
    let erased = inbound(cx).erase.erase_all(&ids).await?;
    Ok(ok(json!({ "erased": erased.iter().map(ToString::to_string).collect::<Vec<_>>() })))
}

/// The people in the user's life, by name, with the current links between them (ADR 0033).
#[route(GET "/relations")]
async fn list_relations(cx: &Cx) -> Result<JsonResponse> {
    let listed = inbound(cx).relations.list().await?;
    Ok(ok(Value::Array(listed.iter().map(dto::relation_listing).collect())))
}

fn relation_not_found() -> JsonResponse {
    problem(StatusCode::NOT_FOUND, "relation-not-found", None)
}

/// What Erase of the Relation destroys, for the confirmation to list. It erases nothing.
#[route(GET "/relations/{id}/facts")]
async fn relation_facts(cx: &Cx) -> Result<JsonResponse> {
    let Some(id) = uuid_param(cx).map(RelationId) else { return Ok(relation_not_found()) };
    Ok(match inbound(cx).relations.held(id).await? {
        Some(held) => ok(Value::Array(held.iter().map(dto::erasable_fact).collect())),
        None => relation_not_found(),
    })
}

/// Erase Subject, confirmed in the client over the exact Facts it listed (ADR 0013, ADR 0033). No model tool reaches
/// this route.
#[route(POST "/relations/{id}/erase")]
async fn erase_relation(cx: &Cx, JsonBody(body): JsonBody<EraseFactsRequest>) -> Result<JsonResponse> {
    let Some(id) = uuid_param(cx).map(RelationId) else { return Ok(relation_not_found()) };
    let shown = match dto::fact_ids(&body) {
        Ok(ids) => ids,
        Err(field) => return Ok(problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(field))),
    };
    Ok(match inbound(cx).erase.erase_subject(id, &shown).await? {
        SubjectErasure::Erased(erased) => {
            ok(json!({ "erased": erased.iter().map(ToString::to_string).collect::<Vec<_>>() }))
        }
        SubjectErasure::Unknown => relation_not_found(),
        SubjectErasure::Changed => problem(
            StatusCode::CONFLICT,
            "relation-changed",
            Some("The Relation holds a Fact the confirmation did not list. Nothing was erased".into()),
        ),
    })
}

/// Correct applied to a misheard name (ADR 0033). The Facts and links stay.
#[route(PUT "/relations/{id}/name")]
async fn rename_relation(cx: &Cx, JsonBody(body): JsonBody<RelationName>) -> Result<JsonResponse> {
    let Some(id) = uuid_param(cx).map(RelationId) else { return Ok(relation_not_found()) };
    Ok(match inbound(cx).relations.rename(id, &body.name).await? {
        Rename::Renamed(relation) => ok(dto::relation(&relation)),
        Rename::Unknown => relation_not_found(),
        Rename::Blank => problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("name".into())),
        Rename::Taken(other) => problem(
            StatusCode::CONFLICT,
            "name-taken",
            Some(format!(
                "{} is another Relation. Say that the two names are one person, or erase one",
                other.name
            )),
        ),
    })
}

/// The answer to a change of a Relation's mail addresses (ADR 0072).
fn address_changed(change: AddressChange) -> JsonResponse {
    match change {
        AddressChange::Changed(listing) => ok(dto::relation_listing(&listing)),
        AddressChange::Unknown => relation_not_found(),
        AddressChange::NotHeld => problem(StatusCode::NOT_FOUND, "address-not-held", None),
        AddressChange::Invalid => problem(
            StatusCode::BAD_REQUEST,
            "invalid-address",
            Some("That is not a mail address the assistant can search for".into()),
        ),
        AddressChange::Taken(other) => problem(
            StatusCode::CONFLICT,
            "address-taken",
            Some(format!("{} has this address. Remove it there first", other.name)),
        ),
    }
}

/// The user gives a Relation a mail address (ADR 0072). It is not a Fact.
#[route(PUT "/relations/{id}/addresses/{address}")]
async fn add_relation_address(cx: &Cx) -> Result<JsonResponse> {
    let Some(id) = uuid_param(cx).map(RelationId) else { return Ok(relation_not_found()) };
    let address = path_param::<params::Address>(cx).to_string();
    Ok(address_changed(inbound(cx).relations.add_address(id, &address).await?))
}

#[route(DELETE "/relations/{id}/addresses/{address}")]
async fn remove_relation_address(cx: &Cx) -> Result<JsonResponse> {
    let Some(id) = uuid_param(cx).map(RelationId) else { return Ok(relation_not_found()) };
    let address = path_param::<params::Address>(cx).to_string();
    Ok(address_changed(inbound(cx).relations.remove_address(id, &address).await?))
}

fn project_not_found() -> JsonResponse {
    problem(StatusCode::NOT_FOUND, "project-not-found", None)
}

/// The 409 for a change to a linked item: the description is the id of the item's Extension, so the client can name it.
fn refused(code: &str, extension: String) -> JsonResponse {
    problem(StatusCode::CONFLICT, code, Some(extension))
}

/// The answer to a change in an archived Project: 409, until the user brings it back.
fn answer<T>(result: Result<T, TaskError>, on_done: impl FnOnce(T) -> JsonResponse) -> Result<JsonResponse> {
    match result {
        Ok(done) => Ok(on_done(done)),
        Err(TaskError::Archived) => Ok(problem(StatusCode::CONFLICT, "project-archived", None)),
        Err(TaskError::Linked(Linked::Project, extension)) => Ok(refused("linked-project", extension)),
        Err(TaskError::Linked(Linked::Task, extension)) => Ok(refused("linked-task", extension)),
        Err(TaskError::Linked(Linked::Subtask, extension)) => Ok(refused("linked-subtask", extension)),
        Err(TaskError::Repeats(extension)) => Ok(refused("repeating-task", extension)),
        Err(TaskError::LocalSubtasks(extension)) => Ok(refused("local-subtasks", extension)),
        Err(TaskError::Store(failed)) => Err(failed.into()),
    }
}

fn blank_title() -> JsonResponse {
    problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("title".into()))
}

/// Every Project, first priority first.
#[route(GET "/projects")]
async fn list_projects(cx: &Cx) -> Result<JsonResponse> {
    let projects = inbound(cx).tasks.projects().await?;
    Ok(ok(Value::Array(projects.iter().map(dto::project).collect())))
}

#[route(POST "/projects")]
async fn create_project(cx: &Cx, JsonBody(body): JsonBody<ProjectDraft>) -> Result<JsonResponse> {
    Ok(
        match inbound(cx)
            .tasks
            .create_project(&body.title, body.description.as_deref().unwrap_or_default())
            .await?
        {
            Some(project) => ok(dto::project(&project)),
            None => blank_title(),
        },
    )
}

#[route(PUT "/projects/{id}/position")]
async fn move_project(cx: &Cx, JsonBody(body): JsonBody<Position>) -> Result<JsonResponse> {
    let position = match position(&body) {
        Ok(position) => position,
        Err(invalid) => return Ok(invalid),
    };
    let Some(id) = uuid_param(cx).map(ProjectId) else { return Ok(project_not_found()) };
    Ok(match inbound(cx).tasks.move_project(id, position).await? {
        Some(projects) => ok(Value::Array(projects.iter().map(dto::project).collect())),
        None => project_not_found(),
    })
}

#[route(PUT "/projects/{id}")]
async fn edit_project(cx: &Cx, JsonBody(body): JsonBody<ProjectDraft>) -> Result<JsonResponse> {
    let Some(id) = uuid_param(cx).map(ProjectId) else { return Ok(project_not_found()) };
    answer(
        inbound(cx)
            .tasks
            .edit_project(id, &body.title, body.description.as_deref().unwrap_or_default())
            .await,
        |edit| match edit {
            TaskEdit::Edited(project) => ok(dto::project(&project)),
            TaskEdit::Unknown => project_not_found(),
            TaskEdit::Blank => blank_title(),
        },
    )
}

/// Archives the Project, or brings it back for `archived` false. Its Tasks stay, hidden until it is brought back.
#[route(PUT "/projects/{id}/archived")]
async fn archive_project(cx: &Cx, JsonBody(body): JsonBody<ProjectArchived>) -> Result<JsonResponse> {
    let Some(id) = uuid_param(cx).map(ProjectId) else { return Ok(project_not_found()) };
    answer(inbound(cx).tasks.archive_project(id, body.archived).await, |archived| {
        archived.map_or_else(project_not_found, |project| ok(dto::project(&project)))
    })
}

/// Its Tasks stay, in no Project.
#[route(DELETE "/projects/{id}")]
async fn delete_project(cx: &Cx) -> Result<JsonResponse> {
    let Some(id) = uuid_param(cx) else { return Ok(project_not_found()) };
    answer(inbound(cx).tasks.delete_project(ProjectId(id)).await, |deleted| {
        deleted.map_or_else(project_not_found, |project| ok(dto::project(&project)))
    })
}

/// Every Task of a Project that is not archived, in the one global rank, first priority first.
#[route(GET "/tasks")]
async fn list_all_tasks(cx: &Cx) -> Result<JsonResponse> {
    let tasks = inbound(cx).tasks.all_tasks().await?;
    Ok(ok(Value::Array(tasks.iter().map(dto::task).collect())))
}

/// The Tasks of the archived Projects, in the global rank.
#[route(GET "/archived-tasks")]
async fn list_archived_tasks(cx: &Cx) -> Result<JsonResponse> {
    let tasks = inbound(cx).tasks.archived_tasks().await?;
    Ok(ok(Value::Array(tasks.iter().map(dto::task).collect())))
}

fn task_not_found() -> JsonResponse {
    problem(StatusCode::NOT_FOUND, "task-not-found", None)
}

/// `Some(None)` for no Project; None for an id that cannot name one.
fn project_choice(id: Option<String>) -> Option<Option<ProjectId>> {
    match id {
        None => Some(None),
        Some(id) => id.parse().ok().map(|id| Some(ProjectId(id))),
    }
}

/// A due day as `YYYY-MM-DD`, or none for null. Err, answering invalid-fields, for anything else.
fn due_day(due: Option<String>) -> std::result::Result<Option<NaiveDate>, JsonResponse> {
    due.map(|day| NaiveDate::parse_from_str(&day, "%Y-%m-%d"))
        .transpose()
        .map_err(|_| problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("due".into())))
}

/// The generated type reads an i64 (wirespec#803, issue 3): a negative position is refused as when the route read a
/// usize.
fn position(body: &Position) -> std::result::Result<usize, JsonResponse> {
    usize::try_from(body.position)
        .map_err(|_| problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("position".into())))
}

/// The values the form was opened with, when the request names them.
fn base_fields(base: Option<TaskBase>) -> std::result::Result<Option<Fields>, JsonResponse> {
    let Some(base) = base else { return Ok(None) };
    Ok(Some(Fields { title: base.title, description: base.description, due: due_day(base.due)? }))
}

#[route(POST "/tasks")]
async fn create_task(cx: &Cx, JsonBody(body): JsonBody<TaskDraft>) -> Result<JsonResponse> {
    let due = match due_day(body.due) {
        Ok(due) => due,
        Err(invalid) => return Ok(invalid),
    };
    let Some(project) = project_choice(body.project_id) else { return Ok(project_not_found()) };
    let created = inbound(cx)
        .tasks
        .create_task(project, &body.title, body.description.as_deref().unwrap_or_default(), due)
        .await;
    if let Ok(TaskCreation::Created(task)) = &created {
        sync_soon(cx, task.waiting_for()).await;
    }
    answer(created, |created| match created {
        TaskCreation::Created(task) => ok(dto::task(&task)),
        TaskCreation::UnknownProject => project_not_found(),
        TaskCreation::Blank => blank_title(),
    })
}

#[route(PUT "/tasks/{id}/position")]
async fn move_task(cx: &Cx, JsonBody(body): JsonBody<Position>) -> Result<JsonResponse> {
    let position = match position(&body) {
        Ok(position) => position,
        Err(invalid) => return Ok(invalid),
    };
    let Some(id) = uuid_param(cx).map(TaskId) else { return Ok(task_not_found()) };
    answer(inbound(cx).tasks.move_task(id, position).await, |moved| match moved {
        Some(tasks) => ok(Value::Array(tasks.iter().map(dto::task).collect())),
        None => task_not_found(),
    })
}

#[route(PUT "/tasks/{id}/project")]
async fn assign_task(cx: &Cx, JsonBody(body): JsonBody<TaskProject>) -> Result<JsonResponse> {
    let Some(id) = uuid_param(cx).map(TaskId) else { return Ok(task_not_found()) };
    let Some(project) = project_choice(body.project_id) else { return Ok(project_not_found()) };
    answer(inbound(cx).tasks.assign_task(id, project).await, |assigned| match assigned {
        TaskAssignment::Assigned(task) => ok(dto::task(&task)),
        TaskAssignment::UnknownTask => task_not_found(),
        TaskAssignment::UnknownProject => project_not_found(),
    })
}

#[route(PUT "/tasks/{id}")]
async fn edit_task(cx: &Cx, JsonBody(body): JsonBody<TaskChange>) -> Result<JsonResponse> {
    let due = match due_day(body.due) {
        Ok(due) => due,
        Err(invalid) => return Ok(invalid),
    };
    let base = match base_fields(body.base) {
        Ok(base) => base,
        Err(invalid) => return Ok(invalid),
    };
    let Some(id) = uuid_param(cx).map(TaskId) else { return Ok(task_not_found()) };
    let edit = inbound(cx)
        .tasks
        .edit_task_with_base(
            id,
            &body.title,
            body.description.as_deref().unwrap_or_default(),
            due,
            base.as_ref(),
        )
        .await;
    if let Ok(TaskEdit::Edited(task)) = &edit {
        sync_soon(cx, task.waiting_for()).await;
    }
    answer(edit, |edit| match edit {
        TaskEdit::Edited(task) => ok(dto::task(&task)),
        TaskEdit::Unknown => task_not_found(),
        TaskEdit::Blank => blank_title(),
    })
}

/// A change waits for the next Sync of its Extension, which would be minutes away: ask for one now (it runs in the background, so
/// nothing here waits on the Connector). The time in which both sides can change one task shrinks to seconds. The change
/// is stored already, so a Sync view that cannot be read is no reason to fail the request: the next Sync sends it.
async fn sync_soon(cx: &Cx, extension: Option<&str>) {
    if let Some(extension) = extension
        && let Err(error) = inbound(cx).sync.run_now(extension).await
    {
        tracing::warn!(error = ?error, "a Sync could not be requested after a change");
    }
}

#[route(DELETE "/tasks/{id}/replaced")]
async fn dismiss_replaced(cx: &Cx) -> Result<JsonResponse> {
    let Some(id) = uuid_param(cx) else { return Ok(task_not_found()) };
    Ok(inbound(cx)
        .tasks
        .dismiss_replaced_task(TaskId(id))
        .await?
        .map_or_else(task_not_found, |task| ok(dto::task(&task))))
}

/// Keeps its place in the global rank.
#[route(PUT "/tasks/{id}/done")]
async fn set_task_done(cx: &Cx, JsonBody(body): JsonBody<TaskDone>) -> Result<JsonResponse> {
    let Some(id) = uuid_param(cx) else { return Ok(task_not_found()) };
    let done = inbound(cx).tasks.set_task_done(TaskId(id), body.done).await;
    if let Ok(Some(task)) = &done {
        sync_soon(cx, task.waiting_for()).await;
    }
    answer(done, |done| done.map_or_else(task_not_found, |task| ok(dto::task(&task))))
}

#[route(DELETE "/tasks/{id}")]
async fn delete_task(cx: &Cx) -> Result<JsonResponse> {
    let Some(id) = uuid_param(cx) else { return Ok(task_not_found()) };
    let deleted = inbound(cx).tasks.delete_task(TaskId(id)).await;
    if let Ok(Some(task)) = &deleted {
        sync_soon(cx, task.waiting_for()).await;
    }
    answer(deleted, |deleted| deleted.map_or_else(task_not_found, |task| ok(dto::task(&task))))
}

fn subtask_not_found() -> JsonResponse {
    problem(StatusCode::NOT_FOUND, "subtask-not-found", None)
}

/// Every Subtask of every Task, grouped by Task. None is a Task: they are not in `/tasks`.
#[route(GET "/subtasks")]
async fn list_subtasks(cx: &Cx) -> Result<JsonResponse> {
    let subtasks = inbound(cx).tasks.all_subtasks().await?;
    Ok(ok(Value::Array(subtasks.iter().map(dto::subtask).collect())))
}

#[route(POST "/tasks/{id}/subtasks")]
async fn create_subtask(cx: &Cx, JsonBody(body): JsonBody<TaskChange>) -> Result<JsonResponse> {
    let due = match due_day(body.due) {
        Ok(due) => due,
        Err(invalid) => return Ok(invalid),
    };
    let Some(task) = uuid_param(cx).map(TaskId) else { return Ok(task_not_found()) };
    let created = inbound(cx)
        .tasks
        .create_subtask(task, &body.title, body.description.as_deref().unwrap_or_default(), due)
        .await;
    if let Ok(SubtaskCreation::Created(subtask)) = &created {
        sync_soon(cx, subtask.waiting_for()).await;
    }
    answer(created, |created| match created {
        SubtaskCreation::Created(subtask) => ok(dto::subtask(&subtask)),
        SubtaskCreation::UnknownTask => task_not_found(),
        SubtaskCreation::Blank => blank_title(),
    })
}

#[route(PUT "/subtasks/{id}/position")]
async fn move_subtask(cx: &Cx, JsonBody(body): JsonBody<Position>) -> Result<JsonResponse> {
    let position = match position(&body) {
        Ok(position) => position,
        Err(invalid) => return Ok(invalid),
    };
    let Some(id) = uuid_param(cx).map(SubtaskId) else { return Ok(subtask_not_found()) };
    answer(inbound(cx).tasks.move_subtask(id, position).await, |moved| match moved {
        Some(subtasks) => ok(Value::Array(subtasks.iter().map(dto::subtask).collect())),
        None => subtask_not_found(),
    })
}

#[route(PUT "/subtasks/{id}")]
async fn edit_subtask(cx: &Cx, JsonBody(body): JsonBody<TaskChange>) -> Result<JsonResponse> {
    let due = match due_day(body.due) {
        Ok(due) => due,
        Err(invalid) => return Ok(invalid),
    };
    let base = match base_fields(body.base) {
        Ok(base) => base,
        Err(invalid) => return Ok(invalid),
    };
    let Some(id) = uuid_param(cx).map(SubtaskId) else { return Ok(subtask_not_found()) };
    let edit = inbound(cx)
        .tasks
        .edit_subtask_with_base(
            id,
            &body.title,
            body.description.as_deref().unwrap_or_default(),
            due,
            base.as_ref(),
        )
        .await;
    if let Ok(TaskEdit::Edited(subtask)) = &edit {
        sync_soon(cx, subtask.waiting_for()).await;
    }
    answer(edit, |edit| match edit {
        TaskEdit::Edited(subtask) => ok(dto::subtask(&subtask)),
        TaskEdit::Unknown => subtask_not_found(),
        TaskEdit::Blank => blank_title(),
    })
}

#[route(DELETE "/subtasks/{id}/replaced")]
async fn dismiss_replaced_subtask(cx: &Cx) -> Result<JsonResponse> {
    let Some(id) = uuid_param(cx) else { return Ok(subtask_not_found()) };
    Ok(inbound(cx)
        .tasks
        .dismiss_replaced_subtask(SubtaskId(id))
        .await?
        .map_or_else(subtask_not_found, |subtask| ok(dto::subtask(&subtask))))
}

#[route(PUT "/subtasks/{id}/done")]
async fn set_subtask_done(cx: &Cx, JsonBody(body): JsonBody<TaskDone>) -> Result<JsonResponse> {
    let Some(id) = uuid_param(cx) else { return Ok(subtask_not_found()) };
    let done = inbound(cx).tasks.set_subtask_done(SubtaskId(id), body.done).await;
    if let Ok(Some(subtask)) = &done {
        sync_soon(cx, subtask.waiting_for()).await;
    }
    answer(done, |done| done.map_or_else(subtask_not_found, |subtask| ok(dto::subtask(&subtask))))
}

#[route(DELETE "/subtasks/{id}")]
async fn delete_subtask(cx: &Cx) -> Result<JsonResponse> {
    let Some(id) = uuid_param(cx) else { return Ok(subtask_not_found()) };
    let deleted = inbound(cx).tasks.delete_subtask(SubtaskId(id)).await;
    if let Ok(Some(subtask)) = &deleted {
        sync_soon(cx, subtask.waiting_for()).await;
    }
    answer(deleted, |deleted| deleted.map_or_else(subtask_not_found, |subtask| ok(dto::subtask(&subtask))))
}

/// The ReplyStream channel. A client that connects mid-reply gets a SNAPSHOT first; one that falls behind is closed
/// and reconnects. The router's origin policy refuses a handshake from a page of another origin.
#[route(GET "/sessions/{id}/stream")]
async fn reply_stream(cx: &Cx, upgrade: WebSocketUpgrade) -> Result<Response> {
    let mut subscription = inbound(cx).streams.subscribe(&session_id(cx));
    upgrade.on_upgrade(move |mut socket| async move {
        if let Some(snapshot) = subscription.snapshot.take()
            && socket.send(frame(&snapshot)).await.is_err()
        {
            return;
        }
        loop {
            tokio::select! {
                event = subscription.events.recv() => match event {
                    Ok(event) => {
                        if socket.send(frame(&event)).await.is_err() {
                            return;
                        }
                    }
                    Err(RecvError::Lagged(_)) | Err(RecvError::Closed) => {
                        tracing::debug!("closing a slow reply stream");
                        let _ = socket.close().await;
                        return;
                    }
                },
                incoming = socket.recv() => if incoming.is_none() {
                    return;
                },
            }
        }
    })
}

fn frame(event: &super::stream::ReplyEvent) -> Frame {
    Frame::text(serde_json::to_string(event).expect("a reply event serialises"))
}

fn uuid_param(cx: &Cx) -> Option<uuid::Uuid> {
    path_param::<params::Id>(cx).parse().ok()
}

fn models_unavailable() -> JsonResponse {
    problem(
        StatusCode::SERVICE_UNAVAILABLE,
        "models-unavailable",
        Some("The model server did not answer".into()),
    )
}

/// The assistant's name (ADR 0055).
#[route(GET "/assistant")]
async fn get_assistant(cx: &Cx) -> Result<JsonResponse> {
    Ok(ok(json!({ "name": inbound(cx).assistant.name().await? })))
}

#[route(PUT "/assistant/name")]
async fn rename_assistant(cx: &Cx, JsonBody(body): JsonBody<AssistantName>) -> Result<JsonResponse> {
    Ok(match inbound(cx).assistant.rename(&body.name).await? {
        Some(name) => ok(json!({ "name": name })),
        None => problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("name".into())),
    })
}

/// The Modes the user manages (ADR 0043).
#[route(GET "/modes")]
async fn get_modes(cx: &Cx) -> Result<JsonResponse> {
    let modes = &inbound(cx).modes;
    Ok(ok(dto::mode_catalog(&modes.catalog().await?, modes.prompt_limit().await?)))
}

/// Saves every Mode at once, or none. 400 with code invalid-fields names the field that is out of range.
#[route(PUT "/modes")]
async fn save_modes(cx: &Cx, JsonBody(body): JsonBody<ModeCatalogInput>) -> Result<JsonResponse> {
    let modes = &inbound(cx).modes;
    Ok(match modes.save(dto::into_mode_catalog(body)).await? {
        Ok(catalog) => ok(dto::mode_catalog(&catalog, modes.prompt_limit().await?)),
        Err(invalid) => problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(invalid.field)),
    })
}

/// The chat models the model server serves, and the one the assistant uses now (ADR 0024).
#[route(GET "/models")]
async fn list_models(cx: &Cx) -> Result<JsonResponse> {
    Ok(match inbound(cx).models.list().await {
        Ok(models) => ok(dto::model_list(&models)),
        Err(_) => models_unavailable(),
    })
}

#[route(PUT "/models/current")]
async fn switch_model(cx: &Cx, JsonBody(body): JsonBody<ModelChoice>) -> Result<JsonResponse> {
    Ok(match inbound(cx).models.switch(&body.name).await {
        Ok(ModelSwitch::Switched(models)) => ok(dto::model_list(&models)),
        Ok(ModelSwitch::NotServed(_)) => problem(
            StatusCode::BAD_REQUEST,
            "model-not-served",
            Some(format!("The model server serves no model named {}", body.name)),
        ),
        Ok(ModelSwitch::Fixed) => problem(
            StatusCode::CONFLICT,
            "model-fixed",
            Some("The model server serves only the model it started with".into()),
        ),
        Err(_) => models_unavailable(),
    })
}

/// The Harness Settings (ADR 0036): what the user saved over the configuration, the defaults, which values wait for a
/// restart, the fixed configuration, and whether each secret is set. No secret value is in it.
#[route(GET "/harness")]
async fn get_harness(cx: &Cx) -> Result<JsonResponse> {
    Ok(ok(dto::harness_view(&inbound(cx).harness.view().await)))
}

/// Saves the values of the body over what is saved, all or none. 400 with code invalid-setting names the key that
/// refused it.
#[route(PUT "/harness")]
async fn save_harness(cx: &Cx, JsonBody(body): JsonBody<HarnessSettings>) -> Result<JsonResponse> {
    Ok(match inbound(cx).harness.save(&dto::harness_values(&body)).await? {
        HarnessSave::Saved(view) => ok(dto::harness_view(&view)),
        HarnessSave::Invalid(invalid) => invalid_setting(&invalid),
    })
}

/// Removes every saved value: the configuration applies again.
#[route(DELETE "/harness")]
async fn reset_harness(cx: &Cx) -> Result<JsonResponse> {
    Ok(ok(dto::harness_view(&inbound(cx).harness.reset().await?)))
}

/// The Transcription of voice notes on this machine (ADR 0068): the settings, the models and which are on disk, the
/// program, the server and the install.
#[route(GET "/transcription")]
async fn get_transcription(cx: &Cx) -> Result<JsonResponse> {
    Ok(ok(dto::transcription(&inbound(cx).transcription.view().await)))
}

/// Starts the one install: the program when it is not found, then the chosen model when it is not on disk. 409
/// install-running while one runs; 409 transcription-unconfigured without a server address on loopback.
#[route(POST "/transcription/install")]
async fn install_transcription(cx: &Cx) -> Result<JsonResponse> {
    Ok(match inbound(cx).transcription.install().await {
        InstallOutcome::Started(view) => (StatusCode::ACCEPTED, Json(dto::transcription(&view))),
        InstallOutcome::Refused(InstallRefusal::Running) => {
            problem(StatusCode::CONFLICT, "install-running", Some("An install is already running".into()))
        }
        InstallOutcome::Refused(InstallRefusal::NotConfigured) => problem(
            StatusCode::CONFLICT,
            "transcription-unconfigured",
            Some("transcription.base_url is empty or not on this machine".into()),
        ),
    })
}

/// Deletes a downloaded model, after it stops the server the backend runs with it. 404 for a name not in the list.
#[route(DELETE "/transcription/models/{id}")]
async fn remove_speech_model(cx: &Cx) -> Result<JsonResponse> {
    let name = path_param::<params::Id>(cx).to_string();
    Ok(match inbound(cx).transcription.remove(&name).await? {
        Some(view) => ok(dto::transcription(&view)),
        None => problem(StatusCode::NOT_FOUND, "unknown-model", Some(name)),
    })
}

/// Speech the client recorded in a conversation (ADR 0061): a WAV body, 16 kHz mono 16-bit PCM, at most 64 MiB. The
/// answer is the transcript for the composer; neither the audio nor the text is stored. 503 transcription-off or
/// transcription-unavailable as for a voice note; 422 transcription-unreadable when the server cannot read the audio.
#[route(POST "/transcriptions")]
async fn post_transcription(cx: &Cx, body: Bytes) -> Result<JsonResponse> {
    if body.is_empty() {
        return Ok(problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("body".into())));
    }
    Ok(match inbound(cx).transcription.transcribe(body.to_vec()).await {
        Ok(text) => ok(json!({ "text": text })),
        Err(TranscriptionError::Off(why)) => {
            problem(StatusCode::SERVICE_UNAVAILABLE, "transcription-off", Some(why))
        }
        Err(TranscriptionError::Unavailable(_)) => problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "transcription-unavailable",
            Some("The transcription server did not answer. Try again".into()),
        ),
        Err(TranscriptionError::Failed(_)) => problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "transcription-unreadable",
            Some("The transcription server could not read the audio".into()),
        ),
    })
}

fn invalid_setting(invalid: &InvalidSetting) -> JsonResponse {
    problem(StatusCode::BAD_REQUEST, "invalid-setting", Some(invalid.to_string()))
}

/// Whether the model server has memory for the model, and how much background work waits for it (ADR 0052).
#[route(GET "/models/health")]
async fn model_health(cx: &Cx) -> Result<JsonResponse> {
    Ok(ok(dto::model_health(&inbound(cx).models.health().await?)))
}

#[derive(serde::Deserialize, Default)]
struct CalendarQuery {
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    to: Option<String>,
}

/// The longest span one read lists: the six weeks a month view shows.
const MAX_CALENDAR_DAYS: i64 = 42;

/// The events of the user's calendar (ADR 0023), soonest first: the coming days, or the days `from` up to, not
/// including, `to` in the configured zone.
#[route(GET "/calendar")]
async fn get_calendar(cx: &Cx) -> Result<JsonResponse> {
    let Ok(query) = topcoat::router::parse_query_params::<CalendarQuery>(cx) else {
        return Ok(problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("from, to".into())));
    };
    let day = |text: Option<String>| text.map(|t| chrono::NaiveDate::parse_from_str(&t, "%Y-%m-%d").ok());
    let calendars = &inbound(cx).calendars;
    let zone = calendars.zone().await;
    Ok(match (day(query.from), day(query.to)) {
        (None, None) => ok(dto::listed_calendar(&calendars.events(None).await?, zone)),
        (Some(Some(from)), Some(Some(to))) if from < to && (to - from).num_days() <= MAX_CALENDAR_DAYS => {
            ok(dto::listed_calendar(&calendars.events(Some((from, to))).await?, zone))
        }
        _ => problem(
            StatusCode::BAD_REQUEST,
            "invalid-fields",
            Some(format!("from and to together, from before to, at most {MAX_CALENDAR_DAYS} days apart")),
        ),
    })
}

/// A refused change to a Calendar or an Event as its Problem (ADR 0076).
fn calendar_answer<T>(
    result: Result<T, CalendarRefusal>,
    on_done: impl FnOnce(T) -> JsonResponse,
) -> Result<JsonResponse> {
    Ok(match result {
        Ok(done) => on_done(done),
        Err(CalendarRefusal::NotFound) => problem(StatusCode::NOT_FOUND, "not-found", None),
        Err(CalendarRefusal::Invalid(fields)) => {
            problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(fields))
        }
        Err(CalendarRefusal::LinkedCalendar) => problem(StatusCode::CONFLICT, "linked-calendar", None),
        Err(CalendarRefusal::LastCalendar) => problem(StatusCode::CONFLICT, "last-calendar", None),
        Err(CalendarRefusal::ReadOnly) => problem(StatusCode::CONFLICT, "read-only-calendar", None),
        Err(CalendarRefusal::Store(failed)) => return Err(failed.into()),
    })
}

fn event_input(draft: EventDraft) -> EventInput {
    EventInput {
        calendar_id: draft.calendar_id,
        title: draft.title,
        start: draft.start,
        end: draft.end,
        all_day: draft.all_day,
        location: draft.location,
        notes: draft.notes.unwrap_or_default(),
    }
}

fn id_param(cx: &Cx) -> String {
    path_param::<params::Id>(cx).to_string()
}

#[route(GET "/calendars")]
async fn list_calendars(cx: &Cx) -> Result<JsonResponse> {
    let calendars = inbound(cx).calendars.calendars()?;
    Ok(ok(Value::Array(calendars.iter().map(dto::calendar_info).collect())))
}

#[route(POST "/calendars")]
async fn create_calendar(cx: &Cx, JsonBody(body): JsonBody<CalendarDraft>) -> Result<JsonResponse> {
    calendar_answer(inbound(cx).calendars.create_calendar(&body.name, body.colour.as_deref()), |c| {
        ok(dto::calendar_info(&c))
    })
}

#[route(PUT "/calendars/{id}")]
async fn edit_calendar(cx: &Cx, JsonBody(body): JsonBody<CalendarDraft>) -> Result<JsonResponse> {
    let edited = inbound(cx).calendars.edit_calendar(
        &id_param(cx),
        &body.name,
        body.colour.as_deref(),
        body.assistant_reads,
    );
    calendar_answer(edited, |c| ok(dto::calendar_info(&c)))
}

#[route(DELETE "/calendars/{id}")]
async fn delete_calendar(cx: &Cx) -> Result<JsonResponse> {
    calendar_answer(inbound(cx).calendars.delete_calendar(&id_param(cx)), |c| ok(dto::calendar_info(&c)))
}

#[route(POST "/calendar/events")]
async fn create_event(cx: &Cx, JsonBody(body): JsonBody<EventDraft>) -> Result<JsonResponse> {
    let calendars = &inbound(cx).calendars;
    let zone = calendars.zone().await;
    calendar_answer(calendars.create_event(&event_input(body)).await, |e| ok(dto::calendar_event(&e, zone)))
}

#[route(PUT "/calendar/events/{id}")]
async fn edit_event(cx: &Cx, JsonBody(body): JsonBody<EventDraft>) -> Result<JsonResponse> {
    let calendars = &inbound(cx).calendars;
    let zone = calendars.zone().await;
    let edited = calendars.edit_event(&id_param(cx), &event_input(body)).await;
    calendar_answer(edited, |e| ok(dto::calendar_event(&e, zone)))
}

#[route(DELETE "/calendar/events/{id}")]
async fn delete_event(cx: &Cx) -> Result<JsonResponse> {
    let calendars = &inbound(cx).calendars;
    let zone = calendars.zone().await;
    calendar_answer(calendars.delete_event(&id_param(cx)), |e| ok(dto::calendar_event(&e, zone)))
}

fn ics_calendar((id, name): (String, String)) -> Value {
    json!({ "id": id, "name": name })
}

#[route(GET "/calendars/ics")]
async fn list_ics_calendars(cx: &Cx) -> Result<JsonResponse> {
    let listed = inbound(cx).calendar_addresses.list()?;
    Ok(ok(Value::Array(listed.into_iter().map(ics_calendar).collect())))
}

#[route(POST "/calendars/ics")]
async fn add_ics_calendar(cx: &Cx, JsonBody(body): JsonBody<IcsCalendarDraft>) -> Result<JsonResponse> {
    calendar_answer(inbound(cx).calendar_addresses.add(&body.name, &body.address).await, |c| {
        ok(ics_calendar(c))
    })
}

#[route(DELETE "/calendars/ics/{id}")]
async fn remove_ics_calendar(cx: &Cx) -> Result<JsonResponse> {
    calendar_answer(inbound(cx).calendar_addresses.remove(&id_param(cx)).await, |c| ok(ics_calendar(c)))
}

fn mail_unavailable() -> JsonResponse {
    problem(StatusCode::FAILED_DEPENDENCY, "mail-unavailable", Some("The mailbox did not answer".into()))
}

/// The Gmail labels, for the Mail tab (ADR 0034).
#[route(GET "/mail/labels")]
async fn mail_labels(cx: &Cx) -> Result<JsonResponse> {
    let mail = &inbound(cx).mail;
    Ok(match mail.labels().await {
        Ok(labels) => ok(dto::mail_labels(mail.configured(), &labels)),
        Err(_) => mail_unavailable(),
    })
}

#[derive(serde::Deserialize, Default)]
struct MailQuery {
    #[serde(default)]
    q: Option<String>,
    #[serde(default)]
    after: Option<String>,
}

/// A page of mail matching a Gmail search, newest first; the inbox when `q` is absent. At most 200 mails over all
/// pages (ADR 0034).
#[route(GET "/mail")]
async fn list_mail(cx: &Cx) -> Result<JsonResponse> {
    let query = topcoat::router::parse_query_params::<MailQuery>(cx).unwrap_or_default();
    let mail = &inbound(cx).mail;
    Ok(match mail.search(query.q.as_deref().unwrap_or(""), query.after.as_deref()).await {
        Ok(found) => ok(dto::mail_list(mail.configured(), &found)),
        Err(_) => mail_unavailable(),
    })
}

/// A page of the mails with a saved draft, newest draft first (ADR 0038).
#[route(GET "/mail/drafts")]
async fn list_mail_drafts(cx: &Cx) -> Result<JsonResponse> {
    let query = topcoat::router::parse_query_params::<MailQuery>(cx).unwrap_or_default();
    let inbound = inbound(cx);
    let found = inbound.mail_assist.drafts(query.after.as_deref()).await?;
    Ok(ok(dto::mail_list(inbound.mail.configured(), &found)))
}

/// One mail with its plain-text body (ADR 0034).
#[route(GET "/mail/{id}")]
async fn get_mail(cx: &Cx) -> Result<JsonResponse> {
    let id = path_param::<params::Id>(cx).to_string();
    Ok(match inbound(cx).mail.message(&id).await {
        Ok(Some(found)) => ok(dto::mail_message(&found)),
        Ok(None) => problem(StatusCode::NOT_FOUND, "mail-not-found", None),
        Err(_) => mail_unavailable(),
    })
}

/// The Notebook pages the mail is about (ADR 0072). The mail is read from Gmail and kept nowhere.
#[route(GET "/mail/{id}/related-pages")]
async fn related_mail_pages(cx: &Cx) -> Result<JsonResponse> {
    let id = path_param::<params::Id>(cx).to_string();
    Ok(match inbound(cx).mail.message(&id).await {
        Ok(Some(found)) => ok(dto::related_pages(&inbound(cx).notebook.related(&found).await?)),
        Ok(None) => problem(StatusCode::NOT_FOUND, "mail-not-found", None),
        Err(_) => mail_unavailable(),
    })
}

/// The answer of a mail-assist call: 200 with the view, 404 when there is no such mail, a Problem for each failure.
fn mail_assisted<T>(
    result: Result<Option<T>, MailAssistError>,
    view: impl FnOnce(T) -> Value,
) -> Result<JsonResponse> {
    Ok(match result {
        Ok(Some(found)) => ok(view(found)),
        Ok(None) => problem(StatusCode::NOT_FOUND, "mail-not-found", None),
        Err(MailAssistError::Unavailable(MailAssistUnavailable::Mailbox)) => mail_unavailable(),
        Err(MailAssistError::Unavailable(MailAssistUnavailable::Model)) => problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "model-unavailable",
            Some("The model did not answer with a usable result".into()),
        ),
        Err(MailAssistError::Unavailable(MailAssistUnavailable::Off)) => problem(
            StatusCode::CONFLICT,
            "mail-assist-off",
            Some("Mail assist is switched off under Features".into()),
        ),
        Err(MailAssistError::Unavailable(MailAssistUnavailable::NoRoom)) => problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "mail-too-long",
            Some("The mail is too long for the model".into()),
        ),
        Err(MailAssistError::DraftsFull) => problem(
            StatusCode::CONFLICT,
            "drafts-full",
            Some("The drafts are at their cap; discard one to save this".into()),
        ),
        // Only `create_draft` answers it, and no route calls that.
        Err(MailAssistError::DraftExists) => problem(StatusCode::CONFLICT, "draft-exists", None),
        Err(MailAssistError::Flagged) => problem(
            StatusCode::CONFLICT,
            "mail-flagged",
            Some("The check flagged this mail, so no act is proposed".into()),
        ),
        Err(MailAssistError::Store(error)) => return Err(error.into()),
    })
}

/// What is stored for the mail (ADR 0038). No mailbox call and no model call.
#[route(GET "/mail/{id}/assist")]
async fn get_mail_assist(cx: &Cx) -> Result<JsonResponse> {
    let id = path_param::<params::Id>(cx).to_string();
    mail_assisted(inbound(cx).mail_assist.stored(&id).await.map(Some), |stored| dto::mail_assist(&stored))
}

/// The stored summary, or one the model writes now and that is stored.
#[route(POST "/mail/{id}/summary")]
async fn summarize_mail(cx: &Cx) -> Result<JsonResponse> {
    let id = path_param::<params::Id>(cx).to_string();
    mail_assisted(inbound(cx).mail_assist.summary(&id).await, |summary| json!({ "summary": summary }))
}

/// The stored verdict, or one the model gives now and that is stored.
#[route(POST "/mail/{id}/verdict")]
async fn check_mail(cx: &Cx) -> Result<JsonResponse> {
    let id = path_param::<params::Id>(cx).to_string();
    mail_assisted(inbound(cx).mail_assist.verdict(&id).await, |verdict| dto::mail_verdict(&verdict))
}

/// A reply the model writes now, never stored.
#[route(POST "/mail/{id}/draft/revision")]
async fn revise_mail_draft(cx: &Cx, JsonBody(body): JsonBody<DraftRevisionRequest>) -> Result<JsonResponse> {
    let id = path_param::<params::Id>(cx).to_string();
    let revised = inbound(cx)
        .mail_assist
        .draft_revision(&id, body.current.as_deref(), body.instruction.as_deref())
        .await;
    mail_assisted(revised, |text| json!({ "body": text }))
}

/// Saves the user's draft over the one stored.
#[route(PUT "/mail/{id}/draft")]
async fn save_mail_draft(cx: &Cx, JsonBody(body): JsonBody<MailDraftBody>) -> Result<JsonResponse> {
    let id = path_param::<params::Id>(cx).to_string();
    mail_assisted(inbound(cx).mail_assist.save_draft(&id, &body.body).await, |draft| dto::mail_draft(&draft))
}

/// Deletes the draft of the mail, if there is one.
#[route(DELETE "/mail/{id}/draft")]
async fn delete_mail_draft(cx: &Cx) -> Result<StatusCode> {
    let id = path_param::<params::Id>(cx).to_string();
    inbound(cx).mail_assist.delete_draft(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The stored proposal of one act, or one the model makes now outside any Session (ADR 0066).
#[route(POST "/mail/{id}/proposal")]
async fn propose_mail_act(cx: &Cx) -> Result<JsonResponse> {
    let id = path_param::<params::Id>(cx).to_string();
    mail_assisted(inbound(cx).mail_assist.propose(&id).await, |proposal| dto::mail_proposal(&proposal))
}

/// Removes INBOX from the mail, after an Approval (ADR 0066).
#[route(POST "/mail/{id}/archive")]
async fn archive_mail(cx: &Cx, JsonBody(body): JsonBody<MailActAnswer>) -> Result<JsonResponse> {
    mail_act(cx, MailAct::Archive, body).await
}

/// Adds INBOX to the mail, after an Approval: Undo and Move to inbox (ADR 0066).
#[route(POST "/mail/{id}/unarchive")]
async fn unarchive_mail(cx: &Cx, JsonBody(body): JsonBody<MailActAnswer>) -> Result<JsonResponse> {
    mail_act(cx, MailAct::Unarchive, body).await
}

/// Moves the mail to Spam, after an Approval that is never an Always (ADR 0078).
#[route(POST "/mail/{id}/spam")]
async fn report_spam(cx: &Cx, JsonBody(body): JsonBody<MailActAnswer>) -> Result<JsonResponse> {
    mail_act(cx, MailAct::ReportSpam, body).await
}

/// Moves a mail in Spam back to the inbox, after an Approval: Undo and Not spam (ADR 0078).
#[route(POST "/mail/{id}/unspam")]
async fn unreport_spam(cx: &Cx, JsonBody(body): JsonBody<MailActAnswer>) -> Result<JsonResponse> {
    mail_act(cx, MailAct::UnreportSpam, body).await
}

/// The first request has no choice; the second carries the user's answer. The backend decides what it offers each time.
async fn mail_act(cx: &Cx, act: MailAct, body: MailActAnswer) -> Result<JsonResponse> {
    let id = path_param::<params::Id>(cx).to_string();
    Ok(mail_act_outcome(inbound(cx).mail_acts.act(&id, act, body.choice.map(dto::approval_choice)).await?))
}

/// The outcome of a Vault act: as a mail act, but 424 says the Vault, not the mailbox.
fn vault_act_outcome(outcome: MailActOutcome) -> JsonResponse {
    match outcome {
        MailActOutcome::Unavailable => problem(
            StatusCode::FAILED_DEPENDENCY,
            "mail-unavailable",
            Some("No Vault is in use, or a folder of it cannot be read".into()),
        ),
        other => mail_act_outcome(other),
    }
}

fn mail_act_outcome(outcome: MailActOutcome) -> JsonResponse {
    use pa_contract::model::mail_act_status::MailActStatus;
    match outcome {
        MailActOutcome::Done(request) => ok(dto::mail_act(MailActStatus::DONE, &request)),
        MailActOutcome::ApprovalNeeded(request) => ok(dto::mail_act(MailActStatus::APPROVALNEEDED, &request)),
        MailActOutcome::Denied(request) => ok(dto::mail_act(MailActStatus::DENIED, &request)),
        MailActOutcome::TextStays(request) => ok(dto::mail_act(MailActStatus::STAYS, &request)),
        MailActOutcome::NotOffered => problem(
            StatusCode::BAD_REQUEST,
            "approval-choice-not-offered",
            Some("That choice is not offered for this mail".into()),
        ),
        MailActOutcome::Failed => problem(
            StatusCode::FAILED_DEPENDENCY,
            "mail-act-failed",
            Some("The change was not confirmed. It may have been made".into()),
        ),
        MailActOutcome::Refused => problem(
            StatusCode::CONFLICT,
            "mail-act-refused",
            Some("The change was refused. Nothing was changed".into()),
        ),
        MailActOutcome::Unavailable => mail_unavailable(),
        MailActOutcome::NotInSpam => problem(
            StatusCode::CONFLICT,
            "mail-not-in-spam",
            Some("Nothing was changed: the mail is not in Spam".into()),
        ),
        MailActOutcome::NotInRun => problem(StatusCode::NOT_FOUND, "mail-run-not-found", None),
        MailActOutcome::NotAllowed => problem(StatusCode::CONFLICT, "mail-inform-refused", None),
        MailActOutcome::Invalid => {
            problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("note or text".into()))
        }
    }
}

/// Starts a Mail Inbox Run in the background and answers 202 with the report as it is (ADR 0074).
#[route(POST "/mail/runs")]
async fn run_mail_inbox(cx: &Cx) -> Result<JsonResponse> {
    Ok(match inbound(cx).mail_inbox_runs.run_now().await? {
        Ok(()) => match mail_run_report(cx).await? {
            (StatusCode::OK, body) => (StatusCode::ACCEPTED, body),
            other => other,
        },
        Err(RunRefusal::Mailbox) => mail_unavailable(),
        Err(refusal) => {
            let (code, text) = refusal.code_and_text();
            problem(StatusCode::CONFLICT, code, Some(text.into()))
        }
    })
}

/// The report of the latest Mail Inbox Run (ADR 0074).
#[route(GET "/mail/runs/latest")]
async fn get_mail_run(cx: &Cx) -> Result<JsonResponse> {
    mail_run_report(cx).await
}

async fn mail_run_report(cx: &Cx) -> Result<JsonResponse> {
    Ok(match inbound(cx).mail_inbox_runs.report().await? {
        Some(report) => ok(dto::mail_run_report(&report)),
        None => problem(StatusCode::NOT_FOUND, "mail-run-not-found", None),
    })
}

/// Marks the row of a mail in a report as kept or skipped, and answers the report. Nothing is sent to Gmail (ADR 0074).
#[route(POST "/mail/runs/mails/{id}/close")]
async fn close_mail_run_row(cx: &Cx, JsonBody(body): JsonBody<MailRunCloseRequest>) -> Result<JsonResponse> {
    let id = path_param::<params::Id>(cx).to_string();
    let closed = match body.closed {
        MailRunClose::KEPT => InboxRowClosed::Kept,
        MailRunClose::SKIPPED => InboxRowClosed::Skipped,
    };
    if inbound(cx).mail_inbox_runs.close(&id, closed).await? {
        mail_run_report(cx).await
    } else {
        Ok(problem(StatusCode::NOT_FOUND, "mail-run-not-found", None))
    }
}

/// Makes the Tasks of the Proposals the user ticked, in no Project (ADR 0076). Archive is sent apart, with its Approval.
#[route(POST "/mail/runs/mails/{id}/apply")]
async fn apply_mail_run_row(cx: &Cx, JsonBody(body): JsonBody<MailRunApplyRequest>) -> Result<JsonResponse> {
    let id = path_param::<params::Id>(cx).to_string();
    let mut tasks = Vec::new();
    for task in body.tasks {
        let due = match due_day(task.due) {
            Ok(due) => due,
            Err(invalid) => return Ok(invalid),
        };
        let act = match task.act {
            MailProposalAct::TASK => ProposedAct::Task,
            MailProposalAct::WAITINGFOR => ProposedAct::WaitingFor,
            // The text is the one the run wrote; the title and the day are not read.
            MailProposalAct::REPLY => ProposedAct::Reply,
            _ => return Ok(problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("act".into()))),
        };
        tasks.push(ProposedTask { act, title: task.title, due });
    }
    match inbound(cx).mail_run_acts.apply(&id, &tasks).await? {
        ApplyOutcome::Applied => mail_run_report(cx).await,
        ApplyOutcome::NotInRun => Ok(problem(StatusCode::NOT_FOUND, "mail-run-not-found", None)),
        ApplyOutcome::Refused => Ok(problem(StatusCode::CONFLICT, "mail-run-apply-refused", None)),
        ApplyOutcome::Blank => Ok(problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("tasks".into()))),
        ApplyOutcome::Failed => Ok(problem(StatusCode::INTERNAL_SERVER_ERROR, "mail-run-apply-failed", None)),
        ApplyOutcome::DraftsFull => Ok(problem(StatusCode::CONFLICT, "mail-run-drafts-full", None)),
    }
}

/// Removes the Tasks Apply made for the mail and opens an applied row again (ADR 0076).
#[route(POST "/mail/runs/mails/{id}/undo")]
async fn undo_mail_run_row(cx: &Cx) -> Result<JsonResponse> {
    let id = path_param::<params::Id>(cx).to_string();
    match inbound(cx).mail_run_acts.undo(&id).await? {
        UndoOutcome::Undone => mail_run_report(cx).await,
        UndoOutcome::NotInRun => Ok(problem(StatusCode::NOT_FOUND, "mail-run-not-found", None)),
        UndoOutcome::ProjectArchived => Ok(problem(StatusCode::CONFLICT, "mail-run-undo-archived", None)),
        UndoOutcome::Failed => Ok(problem(StatusCode::INTERNAL_SERVER_ERROR, "mail-run-undo-failed", None)),
    }
}

/// Adds the text the user ticked to a Vault note, after an Approval (ADR 0081). Archive is sent apart.
#[route(POST "/mail/runs/mails/{id}/inform")]
async fn inform_mail_run_row(
    cx: &Cx,
    JsonBody(body): JsonBody<MailRunInformRequest>,
) -> Result<JsonResponse> {
    let id = path_param::<params::Id>(cx).to_string();
    let choice = body.choice.map(dto::approval_choice);
    Ok(vault_act_outcome(inbound(cx).mail_informs.inform(&id, &body.note, &body.text, choice).await?))
}

/// Takes the text Inform wrote out of the Vault note again, after an Approval (ADR 0081).
#[route(POST "/mail/runs/mails/{id}/inform/undo")]
async fn undo_inform_mail_run_row(cx: &Cx, JsonBody(body): JsonBody<MailActAnswer>) -> Result<JsonResponse> {
    let id = path_param::<params::Id>(cx).to_string();
    let choice = body.choice.map(dto::approval_choice);
    Ok(vault_act_outcome(inbound(cx).mail_informs.undo(&id, choice).await?))
}

/// A new Session with the mail, and the saved draft, attached to its opening Message (ADR 0058).
#[route(POST "/mail/{id}/discuss")]
async fn discuss_mail(cx: &Cx) -> Result<JsonResponse> {
    let id = path_param::<params::Id>(cx).to_string();
    match inbound(cx).mail_assist.discuss(&id).await {
        Ok(Some(session_id)) => Ok(match inbound(cx).sessions.get(&session_id).await? {
            Some(view) => ok(dto::session(&view)),
            None => problem(StatusCode::NOT_FOUND, "session-not-found", None),
        }),
        other => mail_assisted(other, |_| Value::Null),
    }
}

/// The task Extensions and their Syncs (ADR 0047): for each the settings, the projects at the Connector and the last Sync.
#[route(GET "/sync")]
async fn get_syncs(cx: &Cx) -> Result<JsonResponse> {
    Ok(ok(Value::Array(inbound(cx).sync.list().await?.iter().map(dto::sync).collect())))
}

fn extension_param(cx: &Cx) -> String {
    path_param::<params::Extension>(cx).to_string()
}

fn extension_not_found() -> JsonResponse {
    problem(StatusCode::NOT_FOUND, "extension-not-found", None)
}

/// The user's answer to what the Extension reads and changes: the standing Approval for the Sync. Starts a Sync.
#[route(POST "/sync/{extension}/connect")]
async fn connect_sync(cx: &Cx) -> Result<JsonResponse> {
    Ok(sync_change(inbound(cx).sync.connect(&extension_param(cx)).await?))
}

#[route(POST "/sync/{extension}/disconnect")]
async fn disconnect_sync(cx: &Cx) -> Result<JsonResponse> {
    Ok(sync_view(inbound(cx).sync.disconnect(&extension_param(cx)).await?))
}

#[route(PUT "/sync/{extension}/settings")]
async fn save_sync_settings(cx: &Cx, JsonBody(body): JsonBody<SyncSettings>) -> Result<JsonResponse> {
    let Ok(interval_minutes) = u32::try_from(body.interval_minutes) else {
        return Ok(problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("intervalMinutes".into())));
    };
    let Ok(unkept) = dto::unkept(&body) else {
        return Ok(problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("unkept".into())));
    };
    let extension = extension_param(cx);
    let saved = inbound(cx).sync.save(&extension, dto::kept(body), interval_minutes, unkept).await?;
    Ok(sync_change(saved))
}

/// Stores the token for the Extension (ADR 0051). The answer is the view, which says only that a token is set.
/// The generated body derives Debug, so it is taken apart where it is read and never held whole.
#[route(PUT "/sync/{extension}/token")]
async fn set_sync_token(cx: &Cx, JsonBody(SyncToken { token }): JsonBody<SyncToken>) -> Result<JsonResponse> {
    Ok(match inbound(cx).sync.set_token(&extension_param(cx), &token).await? {
        SyncChange::Invalid => problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("token".into())),
        change => sync_change(change),
    })
}

#[route(DELETE "/sync/{extension}/token")]
async fn remove_sync_token(cx: &Cx) -> Result<JsonResponse> {
    Ok(sync_change(inbound(cx).sync.remove_token(&extension_param(cx)).await?))
}

#[route(POST "/sync/{extension}/run")]
async fn run_sync(cx: &Cx) -> Result<JsonResponse> {
    Ok(sync_view(inbound(cx).sync.run_now(&extension_param(cx)).await?))
}

fn sync_view(view: Option<SyncView>) -> JsonResponse {
    view.map_or_else(extension_not_found, |view| ok(dto::sync(&view)))
}

fn sync_change(change: SyncChange) -> JsonResponse {
    match change {
        SyncChange::Saved(view) => ok(dto::sync(&view)),
        SyncChange::UnknownExtension => extension_not_found(),
        SyncChange::NoToken => problem(StatusCode::CONFLICT, "no-token", None),
        SyncChange::NotConnected => problem(StatusCode::CONFLICT, "not-connected", None),
        SyncChange::Connected => problem(
            StatusCode::CONFLICT,
            "connected",
            Some("Disconnect before the token is replaced or removed.".into()),
        ),
        SyncChange::ChoiceNeeded => problem(StatusCode::CONFLICT, "choice-needed", None),
        SyncChange::Invalid => {
            problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("intervalMinutes".into()))
        }
    }
}

/// The user's Vault (ADR 0037): the folder in use, where it comes from, and whether it exists now.
#[route(GET "/vault")]
async fn get_vault(cx: &Cx) -> Result<JsonResponse> {
    Ok(ok(dto::vault(&inbound(cx).vault.vault().await?)))
}

/// Saves the Vault the user chose; it takes the place of the configured one. A blank path turns the Vault off.
#[route(PUT "/vault")]
async fn choose_vault(cx: &Cx, JsonBody(body): JsonBody<VaultChoice>) -> Result<JsonResponse> {
    Ok(match inbound(cx).vault.choose(&body.path, body.writable_folder.as_deref()).await? {
        VaultChange::Changed(view) => ok(dto::vault(&view)),
        VaultChange::Refused(VaultRefusal::NotAFolder) => problem(
            StatusCode::BAD_REQUEST,
            "vault-not-a-folder",
            Some("The path is not an existing folder on this machine".into()),
        ),
        VaultChange::Refused(VaultRefusal::WritableFolder(rule)) => {
            problem(StatusCode::BAD_REQUEST, "vault-writable-folder", Some(rule.into()))
        }
    })
}

/// Forgets the saved Vault, so the configured one is used again.
#[route(DELETE "/vault")]
async fn forget_vault(cx: &Cx) -> Result<JsonResponse> {
    Ok(ok(dto::vault(&inbound(cx).vault.forget().await?)))
}

/// Where Rounds stand, with the newest Latest developments (ADR 0040).
#[route(GET "/rounds")]
async fn get_rounds(cx: &Cx) -> Result<JsonResponse> {
    Ok(ok(dto::round_status(&inbound(cx).rounds.status().await?)))
}

/// Runs a Round now. It ignores the switch, the interval and the quiet hours, and gives way to a turn.
#[route(POST "/rounds/run")]
async fn run_round(cx: &Cx) -> Result<JsonResponse> {
    Ok(ok(dto::round_run(&inbound(cx).rounds.run().await?)))
}

/// Only the first answer counts (ADR 0020). The reply to an answer streams over the ReplyStream and is stored.
#[route(POST "/approvals/{id}/answer")]
async fn answer_approval(cx: &Cx, body: Bytes) -> Result<JsonResponse> {
    let not_found = || problem(StatusCode::NOT_FOUND, "approval-not-found", None);
    let Some(id) = uuid_param(cx).map(ApprovalId) else { return Ok(not_found()) };
    let ApprovalAnswer { choice, reason } = read(&body)?;
    let choice = dto::approval_choice(choice);
    Ok(match inbound(cx).approvals.answer(id, choice, reason).await? {
        AnswerOutcome::Unknown => not_found(),
        AnswerOutcome::NotOffered => problem(
            StatusCode::BAD_REQUEST,
            "approval-choice-not-offered",
            Some(format!("The tool does not offer {}", choice.name())),
        ),
        AnswerOutcome::Recorded(approval) => ok(dto::approval_decision(&approval)),
        AnswerOutcome::Conflict(approval) => (StatusCode::CONFLICT, Json(dto::approval_decision(&approval))),
    })
}

/// Requests waiting for an answer, oldest first, for a device that missed the APPROVAL_NEEDED event.
#[route(GET "/approvals/pending")]
async fn pending_approvals(cx: &Cx) -> Result<JsonResponse> {
    let pending = inbound(cx).approvals.pending().await?;
    Ok(ok(json!(pending.iter().map(approval_request).collect::<Vec<_>>())))
}

#[route(GET "/approvals/standing")]
async fn standing_approvals(cx: &Cx) -> Result<JsonResponse> {
    let standing = inbound(cx).approvals.standing_always().await?;
    Ok(ok(Value::Array(standing.iter().map(dto::standing_approval).collect())))
}

/// A revoke applies to the next call.
#[route(DELETE "/approvals/standing/{id}")]
async fn revoke_standing_approval(cx: &Cx) -> Result<JsonResponse> {
    let revoked = match uuid_param(cx) {
        Some(id) => inbound(cx).approvals.revoke(ApprovalId(id)).await?,
        None => None,
    };
    Ok(match revoked {
        Some(standing) => ok(dto::standing_approval(&standing)),
        None => problem(StatusCode::NOT_FOUND, "approval-not-found", None),
    })
}

/// Every Disclosure, newest first.
#[route(GET "/disclosures")]
async fn list_disclosures(cx: &Cx) -> Result<JsonResponse> {
    let disclosures = inbound(cx).approvals.disclosures().await?;
    Ok(ok(Value::Array(disclosures.iter().map(disclosure).collect())))
}

/// Erasing a Fact does not reach a Disclosure: the Connector still holds what it received.
#[route(DELETE "/disclosures/{id}")]
async fn erase_disclosure(cx: &Cx) -> Result<JsonResponse> {
    let erased = match uuid_param(cx) {
        Some(id) => inbound(cx).approvals.erase_disclosure(DisclosureId(id)).await?,
        None => None,
    };
    Ok(match erased {
        Some(erased) => ok(disclosure(&erased)),
        None => problem(StatusCode::NOT_FOUND, "disclosure-not-found", None),
    })
}

/// Every Blocked Call, newest first (ADR 0031).
#[route(GET "/blocked-calls")]
async fn list_blocked_calls(cx: &Cx) -> Result<JsonResponse> {
    let blocked = inbound(cx).approvals.blocked_calls().await?;
    Ok(ok(Value::Array(blocked.iter().map(dto::blocked_call).collect())))
}

#[route(DELETE "/blocked-calls")]
async fn erase_blocked_calls(cx: &Cx) -> Result<JsonResponse> {
    let erased = inbound(cx).approvals.erase_blocked_calls().await?;
    Ok(ok(json!({ "erased": erased })))
}

/// Erase Everything (ADR 0041), confirmed in the client by the typed word. No model tool reaches this route.
#[route(POST "/personal-data/erase")]
async fn erase_everything(cx: &Cx, JsonBody(body): JsonBody<EraseEverythingRequest>) -> Result<JsonResponse> {
    let vault_notes = body.vault_notes.unwrap_or(false);
    Ok(match inbound(cx).erase.erase_everything(&body.confirmation, vault_notes).await? {
        EverythingErasure::Erased { data, notebook_files, vault_notes } => ok(json!({
            "sessions": data.sessions,
            "messages": data.messages,
            "facts": data.facts,
            "relations": data.relations,
            "disclosures": data.disclosures,
            "notebookFiles": notebook_files,
            "vaultNotes": vault_notes.erased,
            "vaultNotesKept": vault_notes.kept,
        })),
        EverythingErasure::NotConfirmed => problem(
            StatusCode::BAD_REQUEST,
            "not-confirmed",
            Some(format!("Type {ERASE_EVERYTHING_CONFIRMATION} to confirm. Nothing was erased")),
        ),
    })
}
