//! The API the clients speak (`session.ws`), through the endpoint code Wirespec generates for it (`wire`), and the reply stream over a WebSocket at
//! `/sessions/{id}/stream`.

mod dto;
mod features;
mod wire;

use chrono::NaiveDate;
pub(crate) use dto::{approval_request, disclosure, memory_shortfall};
use pa_application::harness::{InvalidSetting, MAX_UPLOAD_MB};
use pa_application::port::inbound::{
    AddressChange, AnswerOutcome, ApplyOutcome, CalendarRefusal, DelegationRefusal,
    ERASE_EVERYTHING_CONFIRMATION, EventInput, EverythingErasure, HarnessSave, InstallOutcome, Linked,
    MailAct, MailActOutcome, MailAssistError, MailAssistUnavailable, MailListRefused, MatterChange,
    MatterEvent, ProposedTask, Rename, RetryOutcome, RunRefusal, SendOutcome, SubjectErasure,
    SubtaskCreation, SyncChange, SyncView, TaskAssignment, TaskCreation, TaskEdit, TaskError, UndoOutcome,
    Upload, UploadOutcome, VaultChange, VaultRefusal, VoiceNote, VoiceNoteContent, VoiceNoteOutcome,
};
use pa_application::port::outbound::{DownloadRefusal, InstallRefusal, ModelSwitch, TranscriptionError};
use pa_contract::Wire;
use pa_contract::endpoint as api;
use pa_contract::endpoint::open_reply_stream::OpenReplyStream;
use pa_contract::model::approval_answer::ApprovalAnswer;
use pa_contract::model::assistant_name::AssistantName;
use pa_contract::model::attachment_id::AttachmentId as WireAttachmentId;
use pa_contract::model::audit_export::AuditExport;
use pa_contract::model::audit_page::AuditPage;
use pa_contract::model::draft_revision::DraftRevision;
use pa_contract::model::erased_count::ErasedCount;
use pa_contract::model::erased_everything::ErasedEverything;
use pa_contract::model::erased_facts::ErasedFacts;
use pa_contract::model::event_draft::EventDraft;
use pa_contract::model::ics_calendar::IcsCalendar;
use pa_contract::model::mail_act_answer::MailActAnswer;
use pa_contract::model::mail_act_outcome::MailActOutcome as WireMailActOutcome;
use pa_contract::model::mail_act_status::MailActStatus;
use pa_contract::model::mail_proposal_act::MailProposalAct;
use pa_contract::model::mail_run_close::MailRunClose;
use pa_contract::model::mail_run_report::MailRunReport;
use pa_contract::model::mail_summary_text::MailSummaryText;
use pa_contract::model::matter_message::MatterMessage;
use pa_contract::model::position::Position;
use pa_contract::model::relation_summary::RelationSummary;
use pa_contract::model::send_messages_receipt::SendMessagesReceipt;
use pa_contract::model::session_id::SessionId as WireSessionId;
use pa_contract::model::sync_token::SyncToken;
use pa_contract::model::sync_view::SyncView as WireSyncView;
use pa_contract::model::task_base::TaskBase;
use pa_contract::model::transcript::Transcript;
use pa_contract::model::voice_note_receipt::VoiceNoteReceipt;
use pa_domain::attachment::SENT_TYPES;
use pa_domain::mail::{InboxRowClosed, ProposedAct};
use pa_domain::matter::MatterAnswer;
use pa_domain::model::{
    ApprovalId, AttachmentId, DelegationId, DisclosureId, MatterId, MessageId, ProjectId, RelationId,
    SessionId, SubtaskId, TaskId,
};
use pa_domain::tasks::Fields;
use tokio::sync::broadcast::error::RecvError;
use topcoat::Result;
use topcoat::context::{Cx, context};
use topcoat::router::HeaderValue;
use topcoat::router::content::websocket::{Message as Frame, WebSocketUpgrade};
use topcoat::router::error::{BadRequestError, ContentTooLargeError};
use topcoat::router::response::{Response, response_headers};
use topcoat::router::{
    Body, BodyLimit, Layer, LayerFuture, Next, Path, RouterBuilder, StatusCode, header, route,
};
use wire::{Refused, endpoints, problem};

use features::*;

use super::Inbound;

/// Registers the endpoints of the contract. The router's app context must hold an [`Inbound`].
pub fn routes(builder: RouterBuilder) -> RouterBuilder {
    endpoints! { builder.layer(Problems).route(reply_stream);
        post_messages::PostMessages,
        upload_attachment::UploadAttachment with BodyLimit::max(UPLOAD_LIMIT),
        get_attachment::GetAttachment,
        post_voice_note::PostVoiceNote with BodyLimit::max(VOICE_NOTE_LIMIT),
        post_transcription::PostTranscription with BodyLimit::max(VOICE_NOTE_LIMIT),
        open_session::OpenSession,
        list_sessions::ListSessions,
        get_session::GetSession,
        close_session::CloseSession,
        remove_session_mail::RemoveSessionMail,
        retry_reply::RetryReply,
        cancel_reply::CancelReply,
        get_notebook::GetNotebook,
        get_audit::GetAudit,
        get_assistant::GetAssistant,
        rename_assistant::RenameAssistant,
        get_modes::GetModes,
        save_modes::SaveModes,
        get_model_health::GetModelHealth,
        list_models::ListModels,
        switch_model::SwitchModel,
        list_downloadable_models::ListDownloadableModels,
        start_model_download::StartModelDownload,
        start_hub_login::StartHubLogin,
        get_harness::GetHarness,
        save_harness::SaveHarness,
        reset_harness::ResetHarness,
        get_transcription::GetTranscription,
        install_transcription::InstallTranscription,
        remove_speech_model::RemoveSpeechModel,
        get_calendar::GetCalendar,
        list_calendars::ListCalendars,
        create_calendar::CreateCalendar,
        edit_calendar::EditCalendar,
        delete_calendar::DeleteCalendar,
        create_event::CreateEvent,
        edit_event::EditEvent,
        delete_event::DeleteEvent,
        list_ics_calendars::ListIcsCalendars,
        add_ics_calendar::AddIcsCalendar,
        remove_ics_calendar::RemoveIcsCalendar,
        list_mail_accounts::ListMailAccounts,
        list_mail_labels::ListMailLabels,
        list_mail::ListMail,
        list_mail_drafts::ListMailDrafts,
        get_mail::GetMail,
        related_mail_pages::RelatedMailPages,
        get_mail_assist::GetMailAssist,
        summarize_mail::SummarizeMail,
        check_mail::CheckMail,
        revise_mail_draft::ReviseMailDraft,
        save_mail_draft::SaveMailDraft,
        delete_mail_draft::DeleteMailDraft,
        propose_mail_act::ProposeMailAct,
        archive_mail::ArchiveMail,
        unarchive_mail::UnarchiveMail,
        report_spam::ReportSpam,
        unreport_spam::UnreportSpam,
        run_mail_inbox::RunMailInbox,
        get_mail_run::GetMailRun,
        close_mail_run_row::CloseMailRunRow,
        apply_mail_run_row::ApplyMailRunRow,
        undo_mail_run_row::UndoMailRunRow,
        inform_mail_run_row::InformMailRunRow,
        undo_inform_mail_run_row::UndoInformMailRunRow,
        discuss_mail::DiscussMail,
        get_vault::GetVault,
        choose_vault::ChooseVault,
        forget_vault::ForgetVault,
        get_syncs::GetSyncs,
        connect_sync::ConnectSync,
        disconnect_sync::DisconnectSync,
        save_sync_settings::SaveSyncSettings,
        set_sync_token::SetSyncToken,
        remove_sync_token::RemoveSyncToken,
        run_sync::RunSync,
        get_features::GetFeatures,
        get_feature::GetFeature,
        switch_feature::SwitchFeature,
        save_feature_settings::SaveFeatureSettings,
        set_feature_secret::SetFeatureSecret,
        remove_feature_secret::RemoveFeatureSecret,
        run_feature_action::RunFeatureAction,
        get_feature_media::GetFeatureMedia,
        get_rounds::GetRounds,
        run_round::RunRound,
        list_delegations::ListDelegations,
        get_delegation_progress::GetDelegationProgress,
        draft_delegation::DraftDelegation,
        start_delegation::StartDelegation,
        stop_delegation::StopDelegation,
        delete_delegation::DeleteDelegation,
        list_matters::ListMatters,
        answer_matter::AnswerMatter,
        write_matter_message::WriteMatterMessage,
        dismiss_matter::DismissMatter,
        reopen_matter::ReopenMatter,
        sweep_matters::SweepMatters,
        answer_approval::AnswerApproval,
        list_pending_approvals::ListPendingApprovals,
        list_standing_approvals::ListStandingApprovals,
        revoke_standing_approval::RevokeStandingApproval,
        list_disclosures::ListDisclosures,
        erase_disclosure::EraseDisclosure,
        find_facts::FindFacts,
        erase_facts::EraseFacts,
        erase_everything::EraseEverything,
        list_blocked_calls::ListBlockedCalls,
        erase_blocked_calls::EraseBlockedCalls,
        list_relations::ListRelations,
        relation_facts::RelationFacts,
        erase_relation::EraseRelation,
        rename_relation::RenameRelation,
        add_relation_address::AddRelationAddress,
        remove_relation_address::RemoveRelationAddress,
        list_projects::ListProjects,
        create_project::CreateProject,
        edit_project::EditProject,
        delete_project::DeleteProject,
        archive_project::ArchiveProject,
        move_project::MoveProject,
        list_tasks::ListTasks,
        list_archived_tasks::ListArchivedTasks,
        create_task::CreateTask,
        edit_task::EditTask,
        dismiss_replaced::DismissReplaced,
        delete_task::DeleteTask,
        set_task_done::SetTaskDone,
        move_task::MoveTask,
        assign_task::AssignTask,
        list_subtasks::ListSubtasks,
        create_subtask::CreateSubtask,
        edit_subtask::EditSubtask,
        dismiss_replaced_subtask::DismissReplacedSubtask,
        delete_subtask::DeleteSubtask,
        set_subtask_done::SetSubtaskDone,
        move_subtask::MoveSubtask,
    }
}

/// Every Problem as the contract writes it: the ones the handlers answer, and a body the router refuses before a handler
/// runs, for not being what the endpoint reads or for its size, which the router would answer as plain text.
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
            let refused = if let Some(bad) = error.downcast_ref::<BadRequestError>() {
                let field = bad.path().unwrap_or(bad.description()).to_string();
                &Refused::new(StatusCode::BAD_REQUEST, "invalid-fields", Some(field))
            } else if error.is::<ContentTooLargeError>() {
                &Refused::new(StatusCode::PAYLOAD_TOO_LARGE, "too-large", None)
            } else if let Some(refused) = error.downcast_ref::<Refused>() {
                refused
            } else {
                return Err(error);
            };
            wire::response(refused.raw())
        })
    }
}

fn inbound(cx: &Cx) -> &Inbound {
    context::<Inbound>(cx)
}

fn uuid(id: &str) -> Option<uuid::Uuid> {
    id.parse().ok()
}

fn wire_message_ids(ids: &[MessageId]) -> Vec<pa_contract::model::message_id::MessageId> {
    ids.iter().map(|id| pa_contract::model::message_id::MessageId { value: id.to_string() }).collect()
}

/// The ack is a durable-write acknowledgement (ADR 0010); it does not wait for the reply (ADR 0011).
async fn post_messages(
    cx: &Cx,
    request: api::post_messages::Request,
) -> Result<api::post_messages::Response> {
    let command = match dto::send_messages(request.body) {
        Ok(command) => command,
        Err((code, description)) => {
            return problem(StatusCode::BAD_REQUEST, code, Some(description));
        }
    };
    Ok(match inbound(cx).sessions.send(command).await? {
        SendOutcome::Accepted { session_id, accepted } => {
            api::post_messages::Response200::new(SendMessagesReceipt {
                session_id: WireSessionId { value: session_id.0 },
                accepted: wire_message_ids(&accepted),
            })
            .into()
        }
        SendOutcome::ClosedSession(id) => {
            problem(StatusCode::BAD_REQUEST, "session-closed", Some(format!("Session {id} is closed")))?
        }
        SendOutcome::UnknownSession(id) => {
            problem(StatusCode::BAD_REQUEST, "unknown-session", Some(format!("No session with id {id}")))?
        }
        SendOutcome::InvalidAttachments(reason) => {
            problem(StatusCode::BAD_REQUEST, "invalid-attachments", Some(reason))?
        }
    })
}

/// The largest upload the router buffers; the Harness Settings set the limit of each kind under it (ADR 0059).
const UPLOAD_LIMIT: usize = MAX_UPLOAD_MB as usize * 1024 * 1024;

fn attachment_id(id: &WireAttachmentId) -> Option<AttachmentId> {
    id.validate().then(|| id.value.parse().ok().map(AttachmentId)).flatten()
}

/// A file the user sends with a Message, uploaded before the Message (ADR 0059). The client mints the id; the body is
/// the file, `Content-Type` the type it declares and `Attachment-Name` the file name, percent-encoded UTF-8.
async fn upload_attachment(
    cx: &Cx,
    request: api::upload_attachment::Request,
) -> Result<api::upload_attachment::Response> {
    let invalid = |field: &str| problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(field.to_string()));
    let Some(id) = attachment_id(&request.path.id) else { return invalid("id") };
    let headers = request.headers;
    let upload = Upload {
        id,
        name: dto::percent_decoded(&headers.attachment_name),
        media_type: headers.content_type.unwrap_or_default(),
        bytes: request.body,
    };
    Ok(match inbound(cx).attachments.upload(upload).await? {
        UploadOutcome::Stored(attachment) => {
            api::upload_attachment::Response200::new(dto::attachment(&attachment)).into()
        }
        UploadOutcome::Empty => invalid("body")?,
        UploadOutcome::TooLarge { limit } => problem(
            StatusCode::PAYLOAD_TOO_LARGE,
            "attachment-too-large",
            Some(format!("Files of this kind may be at most {} MiB", limit / (1024 * 1024))),
        )?,
        UploadOutcome::NotTheDeclaredType => problem(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported-media-type",
            Some("The file is not an image or a video of a type the assistant sends".into()),
        )?,
    })
}

/// The bytes with their type, name and span as the contract declares them. The other headers keep the bytes from
/// running as a page of the client's origin, whatever they are, and out of any cache.
async fn get_attachment(
    cx: &Cx,
    request: api::get_attachment::Request,
) -> Result<api::get_attachment::Response> {
    let found = match attachment_id(&request.path.id) {
        Some(id) => inbound(cx).attachments.download(id)?,
        None => None,
    };
    let Some((attachment, bytes)) = found else {
        return problem(StatusCode::NOT_FOUND, "not-found", None);
    };
    // Anything but an image or a video the assistant sends downloads, so a file the user attached never runs as a page
    // of the client's origin.
    let inline = SENT_TYPES.contains(&attachment.media_type.as_str());
    let media_type =
        if inline { attachment.media_type.clone() } else { "application/octet-stream".to_string() };
    let disposition = format!(
        "{}; filename*=UTF-8''{}",
        if inline { "inline" } else { "attachment" },
        dto::percent_encoded(&attachment.name)
    );
    let headers = response_headers(cx);
    for (name, value) in [
        (header::ACCEPT_RANGES, "bytes"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::CONTENT_SECURITY_POLICY, "sandbox"),
        (header::CACHE_CONTROL, "no-store"),
    ] {
        headers.append(name, HeaderValue::from_static(value));
    }
    let total = bytes.len();
    // WebKit plays a video only from ranges, and asks for one before it plays.
    Ok(match request.headers.range.map(|value| byte_range(&value, total)) {
        None => api::get_attachment::Response200::new(media_type, disposition, bytes).into(),
        Some(Some((start, end))) => api::get_attachment::Response206::new(
            media_type,
            disposition,
            format!("bytes {start}-{end}/{total}"),
            bytes[start..=end].to_vec(),
        )
        .into(),
        Some(None) => api::get_attachment::Response416::new(format!("bytes */{total}")).into(),
    })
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
async fn post_voice_note(
    cx: &Cx,
    request: api::post_voice_note::Request,
) -> Result<api::post_voice_note::Response> {
    let invalid = |field: &str| problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(field.to_string()));
    let headers = request.headers;
    let id = headers.voice_note_id;
    let Some(message_id) = id.validate().then(|| id.value.parse().ok()).flatten() else {
        return invalid("Voice-Note-Id");
    };
    let Ok(authored_at) = chrono::DateTime::parse_from_rfc3339(&headers.voice_note_authored_at.value) else {
        return invalid("Voice-Note-Authored-At");
    };
    if request.body.is_empty() {
        return invalid("body");
    }
    let transcript = headers
        .content_type
        .as_deref()
        .and_then(|value| value.split(';').next())
        .is_some_and(|media| media.trim().eq_ignore_ascii_case("text/plain"));
    let content = if transcript {
        match String::from_utf8(request.body) {
            Ok(text) => VoiceNoteContent::Transcript(text),
            Err(_) => return invalid("body"),
        }
    } else {
        VoiceNoteContent::Audio(request.body)
    };
    let note = VoiceNote {
        message_id: MessageId(message_id),
        authored_at: authored_at.with_timezone(&chrono::Utc),
        content,
    };
    let receipt = |session: Option<&SessionId>| -> api::post_voice_note::Response {
        api::post_voice_note::Response200::new(VoiceNoteReceipt {
            message_id: pa_contract::model::message_id::MessageId { value: message_id.to_string() },
            session_id: session.map(|id| WireSessionId { value: id.0.clone() }),
        })
        .into()
    };
    Ok(match inbound(cx).voice_notes.receive(note).await? {
        VoiceNoteOutcome::Stored { session_id } => receipt(Some(&session_id)),
        VoiceNoteOutcome::Silent => receipt(None),
        VoiceNoteOutcome::Unavailable => problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "transcription-unavailable",
            Some("The transcription server did not answer. Send the voice note again later".into()),
        )?,
        VoiceNoteOutcome::Off(why) => {
            problem(StatusCode::SERVICE_UNAVAILABLE, "transcription-off", Some(why))?
        }
        VoiceNoteOutcome::Unreadable => problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "voice-note-unreadable",
            Some("The transcription server could not read the audio".into()),
        )?,
    })
}

/// The user opens a Session (ADR 0011); `onboarding` asks for the Onboarding Session.
async fn open_session(cx: &Cx, request: api::open_session::Request) -> Result<api::open_session::Response> {
    let opened = inbound(cx).sessions.open(request.body.onboarding).await?;
    Ok(api::open_session::Response200::new(dto::session(&opened)).into())
}

async fn list_sessions(cx: &Cx, _: api::list_sessions::Request) -> Result<api::list_sessions::Response> {
    let listed = inbound(cx).sessions.list().await?;
    Ok(api::list_sessions::Response200::new(listed.iter().map(dto::session_summary).collect()).into())
}

fn session_not_found<A>() -> Result<A> {
    problem(StatusCode::NOT_FOUND, "session-not-found", None)
}

async fn get_session(cx: &Cx, request: api::get_session::Request) -> Result<api::get_session::Response> {
    Ok(match inbound(cx).sessions.get(&SessionId(request.path.id.value)).await? {
        Some(view) => api::get_session::Response200::new(dto::session(&view)).into(),
        None => session_not_found()?,
    })
}

/// Only the user closes a Session (ADR 0011). Closing twice keeps the first close time.
async fn close_session(
    cx: &Cx,
    request: api::close_session::Request,
) -> Result<api::close_session::Response> {
    Ok(match inbound(cx).sessions.close(&SessionId(request.path.id.value)).await? {
        Some(view) => api::close_session::Response200::new(dto::session(&view)).into(),
        None => session_not_found()?,
    })
}

/// Blanks the mail attached to the Session (ADR 0058). Replies that quoted it stay.
async fn remove_session_mail(
    cx: &Cx,
    request: api::remove_session_mail::Request,
) -> Result<api::remove_session_mail::Response> {
    Ok(match inbound(cx).sessions.remove_mail(&SessionId(request.path.id.value)).await? {
        Some(view) => api::remove_session_mail::Response200::new(dto::session(&view)).into(),
        None => problem(StatusCode::NOT_FOUND, "mail-not-found", None)?,
    })
}

/// The user asks for a failed reply again (ADR 0052). Only the Messages still unanswered are answered; the reply
/// streams over the ReplyStream.
async fn retry_reply(cx: &Cx, request: api::retry_reply::Request) -> Result<api::retry_reply::Response> {
    let answers = match dto::retry_ids(&request.body) {
        Ok(answers) => answers,
        Err(field) => return problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(field)),
    };
    let id = SessionId(request.path.id.value);
    Ok(match inbound(cx).sessions.retry(&id, &answers).await? {
        RetryOutcome::Queued(queued) => api::retry_reply::Response200::new(SendMessagesReceipt {
            session_id: WireSessionId { value: id.0 },
            accepted: wire_message_ids(&queued),
        })
        .into(),
        RetryOutcome::UnknownSession => session_not_found()?,
        RetryOutcome::ClosedSession => {
            problem(StatusCode::BAD_REQUEST, "session-closed", Some(format!("Session {id} is closed")))?
        }
        RetryOutcome::NothingToRetry => problem(
            StatusCode::CONFLICT,
            "nothing-to-retry",
            Some("Those Messages are answered, wait on an Approval, or are not in the Session".into()),
        )?,
    })
}

/// The user stops the reply being written in the Session. Nothing running is fine.
async fn cancel_reply(cx: &Cx, request: api::cancel_reply::Request) -> Result<api::cancel_reply::Response> {
    inbound(cx).sessions.cancel(&SessionId(request.path.id.value));
    Ok(api::cancel_reply::Response204::new().into())
}

async fn get_notebook(cx: &Cx, _: api::get_notebook::Request) -> Result<api::get_notebook::Response> {
    let reading = inbound(cx).notebook.read().await?;
    Ok(api::get_notebook::Response200::new(dto::notebook(&reading)).into())
}

async fn get_audit(cx: &Cx, _: api::get_audit::Request) -> Result<api::get_audit::Response> {
    let pages = inbound(cx).sessions.audit().await?;
    Ok(api::get_audit::Response200::new(AuditExport {
        pages: pages
            .into_iter()
            .map(|page| AuditPage { path: page.path, title: page.title, markdown: page.markdown })
            .collect(),
    })
    .into())
}

/// The find step of Erase (ADR 0013): destroys nothing. A POST, so the user's words stay out of the URL and its logs.
async fn find_facts(cx: &Cx, request: api::find_facts::Request) -> Result<api::find_facts::Response> {
    let found = inbound(cx).erase.find(&request.body.request).await?;
    Ok(api::find_facts::Response200::new(found.iter().map(dto::erasable_fact).collect()).into())
}

fn erased(ids: &[impl ToString]) -> ErasedFacts {
    ErasedFacts { erased: ids.iter().map(ToString::to_string).collect() }
}

/// Erases the Facts the user confirmed in the client (ADR 0013). No model tool reaches this route.
async fn erase_facts(cx: &Cx, request: api::erase_facts::Request) -> Result<api::erase_facts::Response> {
    let ids = match dto::fact_ids(&request.body) {
        Ok(ids) => ids,
        Err(field) => return problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(field)),
    };
    let erased_ids = inbound(cx).erase.erase_all(&ids).await?;
    Ok(api::erase_facts::Response200::new(erased(&erased_ids)).into())
}

/// The people in the user's life, by name, with the current links between them (ADR 0033).
async fn list_relations(cx: &Cx, _: api::list_relations::Request) -> Result<api::list_relations::Response> {
    let listed = inbound(cx).relations.list().await?;
    Ok(api::list_relations::Response200::new(listed.iter().map(dto::relation_listing).collect()).into())
}

fn relation_not_found<A>() -> Result<A> {
    problem(StatusCode::NOT_FOUND, "relation-not-found", None)
}

/// What Erase of the Relation destroys, for the confirmation to list. It erases nothing.
async fn relation_facts(
    cx: &Cx,
    request: api::relation_facts::Request,
) -> Result<api::relation_facts::Response> {
    let Some(id) = uuid(&request.path.id).map(RelationId) else { return relation_not_found() };
    Ok(match inbound(cx).relations.held(id).await? {
        Some(held) => {
            api::relation_facts::Response200::new(held.iter().map(dto::erasable_fact).collect()).into()
        }
        None => relation_not_found()?,
    })
}

/// Erase Subject, confirmed in the client over the exact Facts it listed (ADR 0013, ADR 0033). No model tool reaches
/// this route.
async fn erase_relation(
    cx: &Cx,
    request: api::erase_relation::Request,
) -> Result<api::erase_relation::Response> {
    let Some(id) = uuid(&request.path.id).map(RelationId) else { return relation_not_found() };
    let shown = match dto::fact_ids(&request.body) {
        Ok(ids) => ids,
        Err(field) => return problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(field)),
    };
    Ok(match inbound(cx).erase.erase_subject(id, &shown).await? {
        SubjectErasure::Erased(erased_ids) => {
            api::erase_relation::Response200::new(erased(&erased_ids)).into()
        }
        SubjectErasure::Unknown => relation_not_found()?,
        SubjectErasure::Changed => problem(
            StatusCode::CONFLICT,
            "relation-changed",
            Some("The Relation holds a Fact the confirmation did not list. Nothing was erased".into()),
        )?,
    })
}

/// Correct applied to a misheard name (ADR 0033). The Facts and links stay.
async fn rename_relation(
    cx: &Cx,
    request: api::rename_relation::Request,
) -> Result<api::rename_relation::Response> {
    let Some(id) = uuid(&request.path.id).map(RelationId) else { return relation_not_found() };
    Ok(match inbound(cx).relations.rename(id, &request.body.name).await? {
        Rename::Renamed(relation) => api::rename_relation::Response200::new(dto::relation(&relation)).into(),
        Rename::Unknown => relation_not_found()?,
        Rename::Blank => problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("name".into()))?,
        Rename::Taken(other) => problem(
            StatusCode::CONFLICT,
            "name-taken",
            Some(format!(
                "{} is another Relation. Say that the two names are one person, or erase one",
                other.name
            )),
        )?,
    })
}

/// The answer to a change of a Relation's mail addresses (ADR 0072).
fn address_changed<A>(change: AddressChange, changed: impl FnOnce(RelationSummary) -> A) -> Result<A> {
    Ok(match change {
        AddressChange::Changed(listing) => changed(dto::relation_listing(&listing)),
        AddressChange::Unknown => relation_not_found()?,
        AddressChange::NotHeld => problem(StatusCode::NOT_FOUND, "address-not-held", None)?,
        AddressChange::Invalid => problem(
            StatusCode::BAD_REQUEST,
            "invalid-address",
            Some("That is not a mail address the assistant can search for".into()),
        )?,
        AddressChange::Taken(other) => problem(
            StatusCode::CONFLICT,
            "address-taken",
            Some(format!("{} has this address. Remove it there first", other.name)),
        )?,
    })
}

/// The user gives a Relation a mail address (ADR 0072). It is not a Fact.
async fn add_relation_address(
    cx: &Cx,
    request: api::add_relation_address::Request,
) -> Result<api::add_relation_address::Response> {
    let Some(id) = uuid(&request.path.id).map(RelationId) else { return relation_not_found() };
    let added = inbound(cx).relations.add_address(id, &request.path.address).await?;
    address_changed(added, |listing| api::add_relation_address::Response200::new(listing).into())
}

async fn remove_relation_address(
    cx: &Cx,
    request: api::remove_relation_address::Request,
) -> Result<api::remove_relation_address::Response> {
    let Some(id) = uuid(&request.path.id).map(RelationId) else { return relation_not_found() };
    let removed = inbound(cx).relations.remove_address(id, &request.path.address).await?;
    address_changed(removed, |listing| api::remove_relation_address::Response200::new(listing).into())
}

fn project_not_found<A>() -> Result<A> {
    problem(StatusCode::NOT_FOUND, "project-not-found", None)
}

/// The 409 for a change to a linked item: the description is the id of the item's Extension, so the client can name it.
fn refused<A>(code: &str, extension: String) -> Result<A> {
    problem(StatusCode::CONFLICT, code, Some(extension))
}

/// The answer to a change in an archived Project: 409, until the user brings it back.
fn answer<T, A>(result: Result<T, TaskError>, on_done: impl FnOnce(T) -> Result<A>) -> Result<A> {
    Ok(match result {
        Ok(done) => on_done(done)?,
        Err(TaskError::Archived) => problem(StatusCode::CONFLICT, "project-archived", None)?,
        Err(TaskError::Linked(Linked::Project, extension)) => refused("linked-project", extension)?,
        Err(TaskError::Linked(Linked::Task, extension)) => refused("linked-task", extension)?,
        Err(TaskError::Linked(Linked::Subtask, extension)) => refused("linked-subtask", extension)?,
        Err(TaskError::Repeats(extension)) => refused("repeating-task", extension)?,
        Err(TaskError::LocalSubtasks(extension)) => refused("local-subtasks", extension)?,
        Err(TaskError::Store(failed)) => return Err(failed.into()),
    })
}

fn blank_title<A>() -> Result<A> {
    problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("title".into()))
}

/// Every Project, first priority first.
async fn list_projects(cx: &Cx, _: api::list_projects::Request) -> Result<api::list_projects::Response> {
    let projects = inbound(cx).tasks.projects().await?;
    Ok(api::list_projects::Response200::new(projects.iter().map(dto::project).collect()).into())
}

async fn create_project(
    cx: &Cx,
    request: api::create_project::Request,
) -> Result<api::create_project::Response> {
    let body = request.body;
    let description = body.description.as_deref().unwrap_or_default();
    Ok(match inbound(cx).tasks.create_project(&body.title, description).await? {
        Some(project) => api::create_project::Response200::new(dto::project(&project)).into(),
        None => blank_title()?,
    })
}

async fn move_project(cx: &Cx, request: api::move_project::Request) -> Result<api::move_project::Response> {
    let Some(position) = position(&request.body) else { return invalid_position() };
    let Some(id) = uuid(&request.path.id).map(ProjectId) else { return project_not_found() };
    Ok(match inbound(cx).tasks.move_project(id, position).await? {
        Some(projects) => {
            api::move_project::Response200::new(projects.iter().map(dto::project).collect()).into()
        }
        None => project_not_found()?,
    })
}

async fn edit_project(cx: &Cx, request: api::edit_project::Request) -> Result<api::edit_project::Response> {
    let Some(id) = uuid(&request.path.id).map(ProjectId) else { return project_not_found() };
    let body = request.body;
    let description = body.description.as_deref().unwrap_or_default();
    answer(inbound(cx).tasks.edit_project(id, &body.title, description).await, |edit| match edit {
        TaskEdit::Edited(project) => Ok(api::edit_project::Response200::new(dto::project(&project)).into()),
        TaskEdit::Unknown => project_not_found(),
        TaskEdit::Blank => blank_title(),
    })
}

/// Archives the Project, or brings it back for `archived` false. Its Tasks stay, hidden until it is brought back.
async fn archive_project(
    cx: &Cx,
    request: api::archive_project::Request,
) -> Result<api::archive_project::Response> {
    let Some(id) = uuid(&request.path.id).map(ProjectId) else { return project_not_found() };
    answer(inbound(cx).tasks.archive_project(id, request.body.archived).await, |archived| match archived {
        Some(project) => Ok(api::archive_project::Response200::new(dto::project(&project)).into()),
        None => project_not_found(),
    })
}

/// Its Tasks stay, in no Project.
async fn delete_project(
    cx: &Cx,
    request: api::delete_project::Request,
) -> Result<api::delete_project::Response> {
    let Some(id) = uuid(&request.path.id).map(ProjectId) else { return project_not_found() };
    answer(inbound(cx).tasks.delete_project(id).await, |deleted| match deleted {
        Some(project) => Ok(api::delete_project::Response200::new(dto::project(&project)).into()),
        None => project_not_found(),
    })
}

/// Every Task of a Project that is not archived, in the one global rank, first priority first.
async fn list_tasks(cx: &Cx, _: api::list_tasks::Request) -> Result<api::list_tasks::Response> {
    let tasks = inbound(cx).tasks.all_tasks().await?;
    Ok(api::list_tasks::Response200::new(tasks.iter().map(dto::task).collect()).into())
}

/// The Tasks of the archived Projects, in the global rank.
async fn list_archived_tasks(
    cx: &Cx,
    _: api::list_archived_tasks::Request,
) -> Result<api::list_archived_tasks::Response> {
    let tasks = inbound(cx).tasks.archived_tasks().await?;
    Ok(api::list_archived_tasks::Response200::new(tasks.iter().map(dto::task).collect()).into())
}

fn task_not_found<A>() -> Result<A> {
    problem(StatusCode::NOT_FOUND, "task-not-found", None)
}

/// `Some(None)` for no Project; None for an id that cannot name one.
fn project_choice(id: Option<String>) -> Option<Option<ProjectId>> {
    match id {
        None => Some(None),
        Some(id) => id.parse().ok().map(|id| Some(ProjectId(id))),
    }
}

/// A due day as `YYYY-MM-DD`, or none for null. None for anything else, which is answered invalid-fields.
fn due_day(due: Option<String>) -> Option<Option<NaiveDate>> {
    due.map(|day| NaiveDate::parse_from_str(&day, "%Y-%m-%d")).transpose().ok()
}

fn invalid_due<A>() -> Result<A> {
    problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("due".into()))
}

fn position(body: &Position) -> Option<usize> {
    body.position.validate().then_some(body.position.value as usize)
}

fn invalid_position<A>() -> Result<A> {
    problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("position".into()))
}

/// The values the form was opened with, when the request names them. None for a due day that is not one.
fn base_fields(base: Option<TaskBase>) -> Option<Option<Fields>> {
    let Some(base) = base else { return Some(None) };
    Some(Some(Fields { title: base.title, description: base.description, due: due_day(base.due)? }))
}

async fn create_task(cx: &Cx, request: api::create_task::Request) -> Result<api::create_task::Response> {
    let body = request.body;
    let Some(due) = due_day(body.due) else { return invalid_due() };
    let Some(project) = project_choice(body.project_id) else { return project_not_found() };
    let created = inbound(cx)
        .tasks
        .create_task(project, &body.title, body.description.as_deref().unwrap_or_default(), due)
        .await;
    answer(created, |created| match created {
        TaskCreation::Created(task) => Ok(api::create_task::Response200::new(dto::task(&task)).into()),
        TaskCreation::UnknownProject => project_not_found(),
        TaskCreation::Blank => blank_title(),
    })
}

async fn move_task(cx: &Cx, request: api::move_task::Request) -> Result<api::move_task::Response> {
    let Some(position) = position(&request.body) else { return invalid_position() };
    let Some(id) = uuid(&request.path.id).map(TaskId) else { return task_not_found() };
    answer(inbound(cx).tasks.move_task(id, position).await, |moved| match moved {
        Some(tasks) => Ok(api::move_task::Response200::new(tasks.iter().map(dto::task).collect()).into()),
        None => task_not_found(),
    })
}

async fn assign_task(cx: &Cx, request: api::assign_task::Request) -> Result<api::assign_task::Response> {
    let Some(id) = uuid(&request.path.id).map(TaskId) else { return task_not_found() };
    let Some(project) = project_choice(request.body.project_id) else { return project_not_found() };
    answer(inbound(cx).tasks.assign_task(id, project).await, |assigned| match assigned {
        TaskAssignment::Assigned(task) => Ok(api::assign_task::Response200::new(dto::task(&task)).into()),
        TaskAssignment::UnknownTask => task_not_found(),
        TaskAssignment::UnknownProject => project_not_found(),
    })
}

async fn edit_task(cx: &Cx, request: api::edit_task::Request) -> Result<api::edit_task::Response> {
    let body = request.body;
    let Some(due) = due_day(body.due) else { return invalid_due() };
    let Some(base) = base_fields(body.base) else { return invalid_due() };
    let Some(id) = uuid(&request.path.id).map(TaskId) else { return task_not_found() };
    let description = body.description.as_deref().unwrap_or_default();
    let edit = inbound(cx).tasks.edit_task_with_base(id, &body.title, description, due, base.as_ref()).await;
    answer(edit, |edit| match edit {
        TaskEdit::Edited(task) => Ok(api::edit_task::Response200::new(dto::task(&task)).into()),
        TaskEdit::Unknown => task_not_found(),
        TaskEdit::Blank => blank_title(),
    })
}

async fn dismiss_replaced(
    cx: &Cx,
    request: api::dismiss_replaced::Request,
) -> Result<api::dismiss_replaced::Response> {
    let Some(id) = uuid(&request.path.id).map(TaskId) else { return task_not_found() };
    Ok(match inbound(cx).tasks.dismiss_replaced_task(id).await? {
        Some(task) => api::dismiss_replaced::Response200::new(dto::task(&task)).into(),
        None => task_not_found()?,
    })
}

/// Keeps its place in the global rank.
async fn set_task_done(
    cx: &Cx,
    request: api::set_task_done::Request,
) -> Result<api::set_task_done::Response> {
    let Some(id) = uuid(&request.path.id).map(TaskId) else { return task_not_found() };
    let done = inbound(cx).tasks.set_task_done(id, request.body.done).await;
    answer(done, |done| match done {
        Some(task) => Ok(api::set_task_done::Response200::new(dto::task(&task)).into()),
        None => task_not_found(),
    })
}

async fn delete_task(cx: &Cx, request: api::delete_task::Request) -> Result<api::delete_task::Response> {
    let Some(id) = uuid(&request.path.id).map(TaskId) else { return task_not_found() };
    let deleted = inbound(cx).tasks.delete_task(id).await;
    answer(deleted, |deleted| match deleted {
        Some(task) => Ok(api::delete_task::Response200::new(dto::task(&task)).into()),
        None => task_not_found(),
    })
}

fn subtask_not_found<A>() -> Result<A> {
    problem(StatusCode::NOT_FOUND, "subtask-not-found", None)
}

/// Every Subtask of every Task, grouped by Task. None is a Task: they are not in `/tasks`.
async fn list_subtasks(cx: &Cx, _: api::list_subtasks::Request) -> Result<api::list_subtasks::Response> {
    let subtasks = inbound(cx).tasks.all_subtasks().await?;
    Ok(api::list_subtasks::Response200::new(subtasks.iter().map(dto::subtask).collect()).into())
}

async fn create_subtask(
    cx: &Cx,
    request: api::create_subtask::Request,
) -> Result<api::create_subtask::Response> {
    let body = request.body;
    let Some(due) = due_day(body.due) else { return invalid_due() };
    let Some(task) = uuid(&request.path.id).map(TaskId) else { return task_not_found() };
    let created = inbound(cx)
        .tasks
        .create_subtask(task, &body.title, body.description.as_deref().unwrap_or_default(), due)
        .await;
    answer(created, |created| match created {
        SubtaskCreation::Created(subtask) => {
            Ok(api::create_subtask::Response200::new(dto::subtask(&subtask)).into())
        }
        SubtaskCreation::UnknownTask => task_not_found(),
        SubtaskCreation::Blank => blank_title(),
    })
}

async fn move_subtask(cx: &Cx, request: api::move_subtask::Request) -> Result<api::move_subtask::Response> {
    let Some(position) = position(&request.body) else { return invalid_position() };
    let Some(id) = uuid(&request.path.id).map(SubtaskId) else { return subtask_not_found() };
    answer(inbound(cx).tasks.move_subtask(id, position).await, |moved| match moved {
        Some(subtasks) => {
            Ok(api::move_subtask::Response200::new(subtasks.iter().map(dto::subtask).collect()).into())
        }
        None => subtask_not_found(),
    })
}

async fn edit_subtask(cx: &Cx, request: api::edit_subtask::Request) -> Result<api::edit_subtask::Response> {
    let body = request.body;
    let Some(due) = due_day(body.due) else { return invalid_due() };
    let Some(base) = base_fields(body.base) else { return invalid_due() };
    let Some(id) = uuid(&request.path.id).map(SubtaskId) else { return subtask_not_found() };
    let description = body.description.as_deref().unwrap_or_default();
    let edit =
        inbound(cx).tasks.edit_subtask_with_base(id, &body.title, description, due, base.as_ref()).await;
    answer(edit, |edit| match edit {
        TaskEdit::Edited(subtask) => Ok(api::edit_subtask::Response200::new(dto::subtask(&subtask)).into()),
        TaskEdit::Unknown => subtask_not_found(),
        TaskEdit::Blank => blank_title(),
    })
}

async fn dismiss_replaced_subtask(
    cx: &Cx,
    request: api::dismiss_replaced_subtask::Request,
) -> Result<api::dismiss_replaced_subtask::Response> {
    let Some(id) = uuid(&request.path.id).map(SubtaskId) else { return subtask_not_found() };
    Ok(match inbound(cx).tasks.dismiss_replaced_subtask(id).await? {
        Some(subtask) => api::dismiss_replaced_subtask::Response200::new(dto::subtask(&subtask)).into(),
        None => subtask_not_found()?,
    })
}

async fn set_subtask_done(
    cx: &Cx,
    request: api::set_subtask_done::Request,
) -> Result<api::set_subtask_done::Response> {
    let Some(id) = uuid(&request.path.id).map(SubtaskId) else { return subtask_not_found() };
    let done = inbound(cx).tasks.set_subtask_done(id, request.body.done).await;
    answer(done, |done| match done {
        Some(subtask) => Ok(api::set_subtask_done::Response200::new(dto::subtask(&subtask)).into()),
        None => subtask_not_found(),
    })
}

async fn delete_subtask(
    cx: &Cx,
    request: api::delete_subtask::Request,
) -> Result<api::delete_subtask::Response> {
    let Some(id) = uuid(&request.path.id).map(SubtaskId) else { return subtask_not_found() };
    let deleted = inbound(cx).tasks.delete_subtask(id).await;
    answer(deleted, |deleted| match deleted {
        Some(subtask) => Ok(api::delete_subtask::Response200::new(dto::subtask(&subtask)).into()),
        None => subtask_not_found(),
    })
}

/// The ReplyStream channel, over the socket that OpenReplyStream opens. A client that connects mid-reply gets a
/// SNAPSHOT first, and one that connects after a reply was lost gets FAILED; one that falls behind is closed and reconnects. The router's origin policy refuses a handshake from
/// a page of another origin. The upgrade takes the body, so the request is read without one.
#[route(GET "/sessions/{id}/stream")]
async fn reply_stream(cx: &Cx, upgrade: WebSocketUpgrade) -> Result<Response> {
    let raw = wire::raw_request(cx, Body::empty()).await?;
    let request = OpenReplyStream::from_raw_request(&Wire, raw).map_err(wire::unreadable)?;
    let id = SessionId(request.path.id.value);
    if inbound(cx).sessions.get(&id).await?.is_none() {
        return session_not_found();
    }
    // Subscribed before the lost replies are read: one that fails after this point arrives on the stream.
    let mut subscription = inbound(cx).streams.subscribe(&id);
    let lost = super::stream::lost_event(&id, &inbound(cx).sessions.lost(&id)?);
    upgrade.on_upgrade(move |mut socket| async move {
        for first in subscription.snapshot.take().into_iter().chain(lost) {
            if socket.send(frame(&first)).await.is_err() {
                return;
            }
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
    Frame::text(Wire::text(event))
}

fn models_unavailable<A>() -> Result<A> {
    problem(
        StatusCode::SERVICE_UNAVAILABLE,
        "models-unavailable",
        Some("The model server did not answer".into()),
    )
}

/// The assistant's name (ADR 0055).
async fn get_assistant(cx: &Cx, _: api::get_assistant::Request) -> Result<api::get_assistant::Response> {
    let name = inbound(cx).assistant.name().await?;
    Ok(api::get_assistant::Response200::new(AssistantName { name }).into())
}

async fn rename_assistant(
    cx: &Cx,
    request: api::rename_assistant::Request,
) -> Result<api::rename_assistant::Response> {
    Ok(match inbound(cx).assistant.rename(&request.body.name).await? {
        Some(name) => api::rename_assistant::Response200::new(AssistantName { name }).into(),
        None => problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("name".into()))?,
    })
}

/// The Modes the user manages (ADR 0043).
async fn get_modes(cx: &Cx, _: api::get_modes::Request) -> Result<api::get_modes::Response> {
    let modes = &inbound(cx).modes;
    let catalog = dto::mode_catalog(&modes.catalog().await?, modes.prompt_limit().await?);
    Ok(api::get_modes::Response200::new(catalog).into())
}

/// Saves every Mode at once, or none. 400 with code invalid-fields names the field that is out of range.
async fn save_modes(cx: &Cx, request: api::save_modes::Request) -> Result<api::save_modes::Response> {
    let modes = &inbound(cx).modes;
    Ok(match modes.save(dto::into_mode_catalog(request.body)).await? {
        Ok(catalog) => {
            api::save_modes::Response200::new(dto::mode_catalog(&catalog, modes.prompt_limit().await?)).into()
        }
        Err(invalid) => problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(invalid.field))?,
    })
}

/// The chat models the model server serves, and the one the assistant uses now (ADR 0024).
async fn list_models(cx: &Cx, _: api::list_models::Request) -> Result<api::list_models::Response> {
    Ok(match inbound(cx).models.list().await {
        Ok(models) => api::list_models::Response200::new(dto::model_list(&models)).into(),
        Err(_) => models_unavailable()?,
    })
}

async fn switch_model(cx: &Cx, request: api::switch_model::Request) -> Result<api::switch_model::Response> {
    let name = request.body.name;
    Ok(match inbound(cx).models.switch(&name).await {
        Ok(ModelSwitch::Switched(models)) => {
            api::switch_model::Response200::new(dto::model_list(&models)).into()
        }
        Ok(ModelSwitch::NotServed(_)) => problem(
            StatusCode::BAD_REQUEST,
            "model-not-served",
            Some(format!("The model server serves no model named {name}")),
        )?,
        Ok(ModelSwitch::Fixed) => problem(
            StatusCode::CONFLICT,
            "model-fixed",
            Some("The model server serves only the model it started with".into()),
        )?,
        Err(_) => models_unavailable()?,
    })
}

async fn list_downloadable_models(
    cx: &Cx,
    _: api::list_downloadable_models::Request,
) -> Result<api::list_downloadable_models::Response> {
    let models = dto::downloadable_models(&inbound(cx).models.downloadable());
    Ok(api::list_downloadable_models::Response200::new(models).into())
}

async fn start_hub_login(
    cx: &Cx,
    _: api::start_hub_login::Request,
) -> Result<api::start_hub_login::Response> {
    let models = dto::downloadable_models(&inbound(cx).models.log_in_to_hub().await);
    Ok(api::start_hub_login::Response202::new(models).into())
}

/// Starts the download of a chat model in the background (ADR 0092).
async fn start_model_download(
    cx: &Cx,
    request: api::start_model_download::Request,
) -> Result<api::start_model_download::Response> {
    let name = request.body.name;
    Ok(match inbound(cx).models.download(&name) {
        Ok(models) => api::start_model_download::Response202::new(dto::downloadable_models(&models)).into(),
        Err(DownloadRefusal::NotInCatalog) => problem(
            StatusCode::BAD_REQUEST,
            "model-not-in-catalog",
            Some(format!("No model named {name} can be downloaded")),
        )?,
        Err(DownloadRefusal::Running) => {
            problem(StatusCode::CONFLICT, "download-running", Some("A download is already running".into()))?
        }
        Err(DownloadRefusal::OnDisk) => {
            problem(StatusCode::CONFLICT, "model-on-disk", Some(format!("{name} is already on disk")))?
        }
    })
}

/// The Harness Settings (ADR 0036): what the user saved over the configuration, the defaults, which values wait for a
/// restart, the fixed configuration, and whether each secret is set. No secret value is in it.
async fn get_harness(cx: &Cx, _: api::get_harness::Request) -> Result<api::get_harness::Response> {
    let view = inbound(cx).harness.view().await;
    Ok(api::get_harness::Response200::new(dto::harness_view(&view)).into())
}

/// Saves the values of the body over what is saved, all or none. 400 with code invalid-setting names the key that
/// refused it.
async fn save_harness(cx: &Cx, request: api::save_harness::Request) -> Result<api::save_harness::Response> {
    Ok(match inbound(cx).harness.save(&dto::harness_values(&request.body)).await? {
        HarnessSave::Saved(view) => api::save_harness::Response200::new(dto::harness_view(&view)).into(),
        HarnessSave::Invalid(invalid) => invalid_setting(&invalid)?,
    })
}

/// Removes every saved value: the configuration applies again.
async fn reset_harness(cx: &Cx, _: api::reset_harness::Request) -> Result<api::reset_harness::Response> {
    let view = inbound(cx).harness.reset().await?;
    Ok(api::reset_harness::Response200::new(dto::harness_view(&view)).into())
}

/// The Transcription of voice notes on this machine (ADR 0068): the settings, the models and which are on disk, the
/// program, the server and the install.
async fn get_transcription(
    cx: &Cx,
    _: api::get_transcription::Request,
) -> Result<api::get_transcription::Response> {
    let view = inbound(cx).transcription.view().await;
    Ok(api::get_transcription::Response200::new(dto::transcription(&view)).into())
}

/// Starts the one install: the program when it is not found, then the chosen model when it is not on disk. 409
/// install-running while one runs; 409 transcription-unconfigured without a server address on loopback.
async fn install_transcription(
    cx: &Cx,
    _: api::install_transcription::Request,
) -> Result<api::install_transcription::Response> {
    Ok(match inbound(cx).transcription.install().await {
        InstallOutcome::Started(view) => {
            api::install_transcription::Response202::new(dto::transcription(&view)).into()
        }
        InstallOutcome::Refused(InstallRefusal::Running) => {
            problem(StatusCode::CONFLICT, "install-running", Some("An install is already running".into()))?
        }
        InstallOutcome::Refused(InstallRefusal::NotConfigured) => problem(
            StatusCode::CONFLICT,
            "transcription-unconfigured",
            Some("transcription.base_url is empty or not on this machine".into()),
        )?,
    })
}

/// Deletes a downloaded model, after it stops the server the backend runs with it. 404 for a name not in the list.
async fn remove_speech_model(
    cx: &Cx,
    request: api::remove_speech_model::Request,
) -> Result<api::remove_speech_model::Response> {
    let name = request.path.name;
    Ok(match inbound(cx).transcription.remove(&name).await? {
        Some(view) => api::remove_speech_model::Response200::new(dto::transcription(&view)).into(),
        None => problem(StatusCode::NOT_FOUND, "unknown-model", Some(name))?,
    })
}

/// Speech the client recorded in a conversation (ADR 0061): a WAV body, 16 kHz mono 16-bit PCM, at most 64 MiB. The
/// answer is the transcript for the composer; neither the audio nor the text is stored. 503 transcription-off or
/// transcription-unavailable as for a voice note; 422 transcription-unreadable when the server cannot read the audio.
async fn post_transcription(
    cx: &Cx,
    request: api::post_transcription::Request,
) -> Result<api::post_transcription::Response> {
    if request.body.is_empty() {
        return problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("body".into()));
    }
    Ok(match inbound(cx).transcription.transcribe(request.body).await {
        Ok(text) => api::post_transcription::Response200::new(Transcript { text }).into(),
        Err(TranscriptionError::Off(why)) => {
            problem(StatusCode::SERVICE_UNAVAILABLE, "transcription-off", Some(why))?
        }
        Err(TranscriptionError::Unavailable(_)) => problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "transcription-unavailable",
            Some("The transcription server did not answer. Try again".into()),
        )?,
        Err(TranscriptionError::Failed(_)) => problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "transcription-unreadable",
            Some("The transcription server could not read the audio".into()),
        )?,
    })
}

fn invalid_setting<A>(invalid: &InvalidSetting) -> Result<A> {
    problem(StatusCode::BAD_REQUEST, "invalid-setting", Some(invalid.to_string()))
}

/// Whether the model server has memory for the model, and how much background work waits for it (ADR 0052).
async fn get_model_health(
    cx: &Cx,
    _: api::get_model_health::Request,
) -> Result<api::get_model_health::Response> {
    let health = inbound(cx).models.health().await?;
    Ok(api::get_model_health::Response200::new(dto::model_health(&health)).into())
}

/// The longest span one read lists: the six weeks a month view shows.
const MAX_CALENDAR_DAYS: i64 = 42;

/// The events of the user's calendar (ADR 0023), soonest first: the coming days, or the days `from` up to, not
/// including, `to` in the configured zone.
async fn get_calendar(cx: &Cx, request: api::get_calendar::Request) -> Result<api::get_calendar::Response> {
    let day = |text: Option<String>| text.map(|t| NaiveDate::parse_from_str(&t, "%Y-%m-%d").ok());
    let calendars = &inbound(cx).calendars;
    let zone = calendars.zone();
    let span = match (day(request.queries.from), day(request.queries.to)) {
        (None, None) => None,
        (Some(Some(from)), Some(Some(to))) if from < to && (to - from).num_days() <= MAX_CALENDAR_DAYS => {
            Some((from, to))
        }
        _ => {
            return problem(
                StatusCode::BAD_REQUEST,
                "invalid-fields",
                Some(format!("from and to together, from before to, at most {MAX_CALENDAR_DAYS} days apart")),
            );
        }
    };
    let events = calendars.events(span)?;
    Ok(api::get_calendar::Response200::new(dto::listed_calendar(&events, zone)).into())
}

/// A refused change to a Calendar or an Event as its Problem (ADR 0077).
fn calendar_answer<T, A>(result: Result<T, CalendarRefusal>, on_done: impl FnOnce(T) -> A) -> Result<A> {
    Ok(match result {
        Ok(done) => on_done(done),
        Err(CalendarRefusal::NotFound) => problem(StatusCode::NOT_FOUND, "not-found", None)?,
        Err(CalendarRefusal::Invalid(fields)) => {
            problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(fields))?
        }
        Err(CalendarRefusal::LinkedCalendar) => problem(StatusCode::CONFLICT, "linked-calendar", None)?,
        Err(CalendarRefusal::LastCalendar) => problem(StatusCode::CONFLICT, "last-calendar", None)?,
        Err(CalendarRefusal::ReadOnly) => problem(StatusCode::CONFLICT, "read-only-calendar", None)?,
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

async fn list_calendars(cx: &Cx, _: api::list_calendars::Request) -> Result<api::list_calendars::Response> {
    let calendars = inbound(cx).calendars.calendars()?;
    Ok(api::list_calendars::Response200::new(calendars.iter().map(dto::calendar_info).collect()).into())
}

async fn create_calendar(
    cx: &Cx,
    request: api::create_calendar::Request,
) -> Result<api::create_calendar::Response> {
    let body = request.body;
    calendar_answer(inbound(cx).calendars.create_calendar(&body.name, body.colour.as_deref()), |c| {
        api::create_calendar::Response200::new(dto::calendar_info(&c)).into()
    })
}

async fn edit_calendar(
    cx: &Cx,
    request: api::edit_calendar::Request,
) -> Result<api::edit_calendar::Response> {
    let body = request.body;
    let edited = inbound(cx).calendars.edit_calendar(
        &request.path.id,
        &body.name,
        body.colour.as_deref(),
        body.assistant_reads,
    );
    calendar_answer(edited, |c| api::edit_calendar::Response200::new(dto::calendar_info(&c)).into())
}

async fn delete_calendar(
    cx: &Cx,
    request: api::delete_calendar::Request,
) -> Result<api::delete_calendar::Response> {
    calendar_answer(inbound(cx).calendars.delete_calendar(&request.path.id), |c| {
        api::delete_calendar::Response200::new(dto::calendar_info(&c)).into()
    })
}

async fn create_event(cx: &Cx, request: api::create_event::Request) -> Result<api::create_event::Response> {
    let calendars = &inbound(cx).calendars;
    let zone = calendars.zone();
    calendar_answer(calendars.create_event(&event_input(request.body)), |e| {
        api::create_event::Response200::new(dto::calendar_event(&e, zone)).into()
    })
}

async fn edit_event(cx: &Cx, request: api::edit_event::Request) -> Result<api::edit_event::Response> {
    let calendars = &inbound(cx).calendars;
    let zone = calendars.zone();
    let edited = calendars.edit_event(&request.path.id, &event_input(request.body));
    calendar_answer(edited, |e| api::edit_event::Response200::new(dto::calendar_event(&e, zone)).into())
}

async fn delete_event(cx: &Cx, request: api::delete_event::Request) -> Result<api::delete_event::Response> {
    let calendars = &inbound(cx).calendars;
    let zone = calendars.zone();
    calendar_answer(calendars.delete_event(&request.path.id), |e| {
        api::delete_event::Response200::new(dto::calendar_event(&e, zone)).into()
    })
}

fn ics_calendar((id, name): (String, String)) -> IcsCalendar {
    IcsCalendar { id, name }
}

async fn list_ics_calendars(
    cx: &Cx,
    _: api::list_ics_calendars::Request,
) -> Result<api::list_ics_calendars::Response> {
    let listed = inbound(cx).calendar_addresses.list()?;
    Ok(api::list_ics_calendars::Response200::new(listed.into_iter().map(ics_calendar).collect()).into())
}

async fn add_ics_calendar(
    cx: &Cx,
    request: api::add_ics_calendar::Request,
) -> Result<api::add_ics_calendar::Response> {
    let body = request.body;
    calendar_answer(inbound(cx).calendar_addresses.add(&body.name, &body.address).await, |c| {
        api::add_ics_calendar::Response200::new(ics_calendar(c)).into()
    })
}

async fn remove_ics_calendar(
    cx: &Cx,
    request: api::remove_ics_calendar::Request,
) -> Result<api::remove_ics_calendar::Response> {
    calendar_answer(inbound(cx).calendar_addresses.remove(&request.path.id).await, |c| {
        api::remove_ics_calendar::Response200::new(ics_calendar(c)).into()
    })
}

fn mail_unavailable<A>() -> Result<A> {
    problem(StatusCode::FAILED_DEPENDENCY, "mail-unavailable", Some("The mailbox did not answer".into()))
}

fn mail_not_found<A>() -> Result<A> {
    problem(StatusCode::NOT_FOUND, "mail-not-found", None)
}

/// The mail accounts the Mail tab can show.
async fn list_mail_accounts(
    cx: &Cx,
    _: api::list_mail_accounts::Request,
) -> Result<api::list_mail_accounts::Response> {
    let accounts = inbound(cx).mail.accounts().into_iter().map(dto::mail_account).collect();
    Ok(api::list_mail_accounts::Response200::new(accounts).into())
}

/// The Gmail labels, for the Mail tab (ADR 0034).
async fn list_mail_labels(
    cx: &Cx,
    _: api::list_mail_labels::Request,
) -> Result<api::list_mail_labels::Response> {
    let mail = &inbound(cx).mail;
    Ok(match mail.labels().await {
        Ok(labels) => {
            api::list_mail_labels::Response200::new(dto::mail_labels(mail.configured(), &labels)).into()
        }
        Err(_) => mail_unavailable()?,
    })
}

/// A page of mail matching a Gmail search, newest first; the inbox when `q` is absent. At most 200 mails over all
/// pages (ADR 0034). Of Gmail when no account is named.
async fn list_mail(cx: &Cx, request: api::list_mail::Request) -> Result<api::list_mail::Response> {
    let queries = request.queries;
    let mail = &inbound(cx).mail;
    let (query, after) = (queries.q.as_deref().unwrap_or(""), queries.after.as_deref());
    let (configured, found) = match &queries.account {
        Some(account) => (true, mail.list(account, query, after).await),
        None => (mail.configured(), mail.search(query, after).await.map_err(MailListRefused::from)),
    };
    Ok(match found {
        Ok(found) => api::list_mail::Response200::new(dto::mail_list(configured, &found)).into(),
        Err(refused @ MailListRefused::Query(_)) => {
            problem(StatusCode::BAD_REQUEST, "mail-search-refused", Some(refused.to_string()))?
        }
        Err(refused @ MailListRefused::SignIn) => {
            problem(StatusCode::FAILED_DEPENDENCY, "mail-sign-in-refused", Some(refused.to_string()))?
        }
        Err(MailListRefused::Unavailable(_)) => mail_unavailable()?,
    })
}

/// A page of the mails with a saved draft, newest draft first (ADR 0038).
async fn list_mail_drafts(
    cx: &Cx,
    request: api::list_mail_drafts::Request,
) -> Result<api::list_mail_drafts::Response> {
    let inbound = inbound(cx);
    let found = inbound.mail_assist.drafts(request.queries.after.as_deref()).await?;
    Ok(api::list_mail_drafts::Response200::new(dto::mail_list(!inbound.mail.accounts().is_empty(), &found))
        .into())
}

/// One mail with its plain-text body (ADR 0034).
async fn get_mail(cx: &Cx, request: api::get_mail::Request) -> Result<api::get_mail::Response> {
    Ok(match inbound(cx).mail.message(&request.path.id).await {
        Ok(Some(found)) => api::get_mail::Response200::new(dto::mail_message(&found)).into(),
        Ok(None) => mail_not_found()?,
        Err(_) => mail_unavailable()?,
    })
}

/// The Notebook pages the mail is about (ADR 0072). The mail is read from Gmail and kept nowhere.
async fn related_mail_pages(
    cx: &Cx,
    request: api::related_mail_pages::Request,
) -> Result<api::related_mail_pages::Response> {
    Ok(match inbound(cx).mail.message(&request.path.id).await {
        Ok(Some(found)) => {
            let related = inbound(cx).notebook.related(&found).await?;
            api::related_mail_pages::Response200::new(dto::related_pages(&related)).into()
        }
        Ok(None) => mail_not_found()?,
        Err(_) => mail_unavailable()?,
    })
}

/// The answer of a mail-assist call: 200 with the view, 404 when there is no such mail, a Problem for each failure.
fn mail_assisted<T, A>(result: Result<Option<T>, MailAssistError>, view: impl FnOnce(T) -> A) -> Result<A> {
    Ok(match result {
        Ok(Some(found)) => view(found),
        Ok(None) => mail_not_found()?,
        Err(error) => mail_assist_refused(error)?,
    })
}

fn mail_assist_refused<A>(error: MailAssistError) -> Result<A> {
    match error {
        MailAssistError::Unavailable(MailAssistUnavailable::Mailbox) => mail_unavailable(),
        MailAssistError::Unavailable(MailAssistUnavailable::Model) => problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "model-unavailable",
            Some("The model did not answer with a usable result".into()),
        ),
        MailAssistError::Unavailable(MailAssistUnavailable::Off) => problem(
            StatusCode::CONFLICT,
            "mail-assist-off",
            Some("Mail assist is switched off under Features".into()),
        ),
        MailAssistError::Unavailable(MailAssistUnavailable::NoRoom) => problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "mail-too-long",
            Some("The mail is too long for the model".into()),
        ),
        MailAssistError::DraftsFull => problem(
            StatusCode::CONFLICT,
            "drafts-full",
            Some("The drafts are at their cap; discard one to save this".into()),
        ),
        // Only `create_draft` answers it, and no route calls that.
        MailAssistError::DraftExists => problem(StatusCode::CONFLICT, "draft-exists", None),
        MailAssistError::Flagged => problem(
            StatusCode::CONFLICT,
            "mail-flagged",
            Some("The check flagged this mail, so no act is proposed".into()),
        ),
        MailAssistError::Store(error) => Err(error.into()),
    }
}

/// What is stored for the mail (ADR 0038). No mailbox call and no model call.
async fn get_mail_assist(
    cx: &Cx,
    request: api::get_mail_assist::Request,
) -> Result<api::get_mail_assist::Response> {
    let stored = inbound(cx).mail_assist.stored(&request.path.id).await.map(Some);
    mail_assisted(stored, |stored| api::get_mail_assist::Response200::new(dto::mail_assist(&stored)).into())
}

/// The stored summary, or one the model writes now and that is stored.
async fn summarize_mail(
    cx: &Cx,
    request: api::summarize_mail::Request,
) -> Result<api::summarize_mail::Response> {
    mail_assisted(inbound(cx).mail_assist.summary(&request.path.id).await, |summary| {
        api::summarize_mail::Response200::new(MailSummaryText { summary }).into()
    })
}

/// The stored verdict, or one the model gives now and that is stored.
async fn check_mail(cx: &Cx, request: api::check_mail::Request) -> Result<api::check_mail::Response> {
    mail_assisted(inbound(cx).mail_assist.verdict(&request.path.id).await, |verdict| {
        api::check_mail::Response200::new(dto::mail_verdict(&verdict)).into()
    })
}

/// A reply the model writes now, never stored.
async fn revise_mail_draft(
    cx: &Cx,
    request: api::revise_mail_draft::Request,
) -> Result<api::revise_mail_draft::Response> {
    let body = request.body;
    let revised = inbound(cx)
        .mail_assist
        .draft_revision(&request.path.id, body.current.as_deref(), body.instruction.as_deref())
        .await;
    mail_assisted(revised, |text| {
        api::revise_mail_draft::Response200::new(DraftRevision { body: text }).into()
    })
}

/// Saves the user's draft over the one stored.
async fn save_mail_draft(
    cx: &Cx,
    request: api::save_mail_draft::Request,
) -> Result<api::save_mail_draft::Response> {
    let saved = inbound(cx).mail_assist.save_draft(&request.path.id, &request.body.body).await;
    mail_assisted(saved, |draft| api::save_mail_draft::Response200::new(dto::mail_draft(&draft)).into())
}

/// Deletes the draft of the mail, if there is one.
async fn delete_mail_draft(
    cx: &Cx,
    request: api::delete_mail_draft::Request,
) -> Result<api::delete_mail_draft::Response> {
    inbound(cx).mail_assist.delete_draft(&request.path.id).await?;
    Ok(api::delete_mail_draft::Response204::new().into())
}

/// The stored proposal of one act, or one the model makes now outside any Session (ADR 0066).
async fn propose_mail_act(
    cx: &Cx,
    request: api::propose_mail_act::Request,
) -> Result<api::propose_mail_act::Response> {
    mail_assisted(inbound(cx).mail_assist.propose(&request.path.id).await, |proposal| {
        api::propose_mail_act::Response200::new(dto::mail_proposal(&proposal)).into()
    })
}

/// Removes INBOX from the mail, after an Approval (ADR 0066).
async fn archive_mail(cx: &Cx, request: api::archive_mail::Request) -> Result<api::archive_mail::Response> {
    let outcome = mail_act(cx, &request.path.id, MailAct::Archive, request.body).await?;
    mail_act_outcome(outcome, |outcome| api::archive_mail::Response200::new(outcome).into())
}

/// Adds INBOX to the mail, after an Approval: Undo and Move to inbox (ADR 0066).
async fn unarchive_mail(
    cx: &Cx,
    request: api::unarchive_mail::Request,
) -> Result<api::unarchive_mail::Response> {
    let outcome = mail_act(cx, &request.path.id, MailAct::Unarchive, request.body).await?;
    mail_act_outcome(outcome, |outcome| api::unarchive_mail::Response200::new(outcome).into())
}

/// Moves the mail to Spam, after an Approval that is never an Always (ADR 0078).
async fn report_spam(cx: &Cx, request: api::report_spam::Request) -> Result<api::report_spam::Response> {
    let outcome = mail_act(cx, &request.path.id, MailAct::ReportSpam, request.body).await?;
    mail_act_outcome(outcome, |outcome| api::report_spam::Response200::new(outcome).into())
}

/// Moves a mail in Spam back to the inbox, after an Approval: Undo and Not spam (ADR 0078).
async fn unreport_spam(
    cx: &Cx,
    request: api::unreport_spam::Request,
) -> Result<api::unreport_spam::Response> {
    let outcome = mail_act(cx, &request.path.id, MailAct::UnreportSpam, request.body).await?;
    mail_act_outcome(outcome, |outcome| api::unreport_spam::Response200::new(outcome).into())
}

/// The first request has no choice; the second carries the user's answer. The backend decides what it offers each time.
async fn mail_act(cx: &Cx, id: &str, act: MailAct, body: MailActAnswer) -> Result<MailActOutcome> {
    Ok(inbound(cx).mail_acts.act(id, act, body.choice.map(dto::approval_choice)).await?)
}

/// The outcome of a Vault act: as a mail act, but 424 says the Vault, not the mailbox.
fn vault_act_outcome<A>(outcome: MailActOutcome, done: impl FnOnce(WireMailActOutcome) -> A) -> Result<A> {
    match outcome {
        MailActOutcome::Unavailable => problem(
            StatusCode::FAILED_DEPENDENCY,
            "mail-unavailable",
            Some("No Vault is in use, or a folder of it cannot be read".into()),
        ),
        other => mail_act_outcome(other, done),
    }
}

fn mail_act_outcome<A>(outcome: MailActOutcome, done: impl FnOnce(WireMailActOutcome) -> A) -> Result<A> {
    Ok(match outcome {
        MailActOutcome::Done(request) => done(dto::mail_act(MailActStatus::DONE, &request)),
        MailActOutcome::ApprovalNeeded(request) => {
            done(dto::mail_act(MailActStatus::APPROVALNEEDED, &request))
        }
        MailActOutcome::Denied(request) => done(dto::mail_act(MailActStatus::DENIED, &request)),
        MailActOutcome::TextStays(request) => done(dto::mail_act(MailActStatus::STAYS, &request)),
        MailActOutcome::NotOffered => problem(
            StatusCode::BAD_REQUEST,
            "approval-choice-not-offered",
            Some("That choice is not offered for this mail".into()),
        )?,
        MailActOutcome::Failed => problem(
            StatusCode::FAILED_DEPENDENCY,
            "mail-act-failed",
            Some("The change was not confirmed. It may have been made".into()),
        )?,
        MailActOutcome::Refused => problem(
            StatusCode::CONFLICT,
            "mail-act-refused",
            Some("The change was refused. Nothing was changed".into()),
        )?,
        MailActOutcome::SignInRefused => problem(
            StatusCode::FAILED_DEPENDENCY,
            "mail-sign-in-refused",
            Some(MailListRefused::SignIn.to_string()),
        )?,
        MailActOutcome::Unavailable => mail_unavailable()?,
        MailActOutcome::NotInSpam => problem(
            StatusCode::CONFLICT,
            "mail-not-in-spam",
            Some("Nothing was changed: the mail is not in Spam".into()),
        )?,
        MailActOutcome::NotInRun => mail_run_not_found()?,
        MailActOutcome::NotAllowed => problem(StatusCode::CONFLICT, "mail-inform-refused", None)?,
        MailActOutcome::Invalid => {
            problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("note or text".into()))?
        }
    })
}

fn mail_run_not_found<A>() -> Result<A> {
    problem(StatusCode::NOT_FOUND, "mail-run-not-found", None)
}

/// Starts a Mail Inbox Run in the background and answers 202 with the report as it is (ADR 0074).
async fn run_mail_inbox(cx: &Cx, _: api::run_mail_inbox::Request) -> Result<api::run_mail_inbox::Response> {
    Ok(match inbound(cx).mail_inbox_runs.run_now().await? {
        Ok(()) => match latest_report(cx).await? {
            Some(report) => api::run_mail_inbox::Response202::new(report).into(),
            None => mail_run_not_found()?,
        },
        Err(RunRefusal::Mailbox) => mail_unavailable()?,
        Err(refusal) => {
            let (code, text) = refusal.code_and_text();
            problem(StatusCode::CONFLICT, code, Some(text.into()))?
        }
    })
}

/// The report of the latest Mail Inbox Run (ADR 0074).
async fn get_mail_run(cx: &Cx, _: api::get_mail_run::Request) -> Result<api::get_mail_run::Response> {
    mail_run_report(cx, |report| api::get_mail_run::Response200::new(report).into()).await
}

async fn latest_report(cx: &Cx) -> Result<Option<MailRunReport>> {
    Ok(inbound(cx).mail_inbox_runs.report().await?.as_ref().map(dto::mail_run_report))
}

async fn mail_run_report<A>(cx: &Cx, found: impl FnOnce(MailRunReport) -> A) -> Result<A> {
    Ok(match latest_report(cx).await? {
        Some(report) => found(report),
        None => mail_run_not_found()?,
    })
}

/// Marks the row of a mail in a report as kept or skipped, and answers the report. Nothing is sent to Gmail (ADR 0074).
async fn close_mail_run_row(
    cx: &Cx,
    request: api::close_mail_run_row::Request,
) -> Result<api::close_mail_run_row::Response> {
    let closed = match request.body.closed {
        MailRunClose::KEPT => InboxRowClosed::Kept,
        MailRunClose::SKIPPED => InboxRowClosed::Skipped,
    };
    if inbound(cx).mail_inbox_runs.close(&request.path.id, closed).await? {
        mail_run_report(cx, |report| api::close_mail_run_row::Response200::new(report).into()).await
    } else {
        mail_run_not_found()
    }
}

/// Makes the Tasks of the Proposals the user ticked, in no Project (ADR 0076). Archive is sent apart, with its Approval.
async fn apply_mail_run_row(
    cx: &Cx,
    request: api::apply_mail_run_row::Request,
) -> Result<api::apply_mail_run_row::Response> {
    let mut tasks = Vec::new();
    for task in request.body.tasks {
        let Some(due) = due_day(task.due) else { return invalid_due() };
        let act = match task.act {
            MailProposalAct::TASK => ProposedAct::Task,
            MailProposalAct::WAITINGFOR => ProposedAct::WaitingFor,
            // The text is the one the run wrote; the title and the day are not read.
            MailProposalAct::REPLY => ProposedAct::Reply,
            _ => return problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("act".into())),
        };
        tasks.push(ProposedTask { act, title: task.title, due });
    }
    Ok(match inbound(cx).mail_run_acts.apply(&request.path.id, &tasks).await? {
        ApplyOutcome::Applied => {
            return mail_run_report(cx, |report| api::apply_mail_run_row::Response200::new(report).into())
                .await;
        }
        ApplyOutcome::NotInRun => mail_run_not_found()?,
        ApplyOutcome::Refused => problem(StatusCode::CONFLICT, "mail-run-apply-refused", None)?,
        ApplyOutcome::Blank => problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("tasks".into()))?,
        ApplyOutcome::Failed => problem(StatusCode::INTERNAL_SERVER_ERROR, "mail-run-apply-failed", None)?,
        ApplyOutcome::DraftsFull => problem(StatusCode::CONFLICT, "mail-run-drafts-full", None)?,
    })
}

/// Removes the Tasks Apply made for the mail and opens an applied row again (ADR 0076).
async fn undo_mail_run_row(
    cx: &Cx,
    request: api::undo_mail_run_row::Request,
) -> Result<api::undo_mail_run_row::Response> {
    Ok(match inbound(cx).mail_run_acts.undo(&request.path.id).await? {
        UndoOutcome::Undone => {
            return mail_run_report(cx, |report| api::undo_mail_run_row::Response200::new(report).into())
                .await;
        }
        UndoOutcome::NotInRun => mail_run_not_found()?,
        UndoOutcome::ProjectArchived => problem(StatusCode::CONFLICT, "mail-run-undo-archived", None)?,
        UndoOutcome::Linked => problem(StatusCode::CONFLICT, "mail-run-undo-linked", None)?,
        UndoOutcome::Failed => problem(StatusCode::INTERNAL_SERVER_ERROR, "mail-run-undo-failed", None)?,
    })
}

/// Adds the text the user ticked to a Vault note, after an Approval (ADR 0081). Archive is sent apart.
async fn inform_mail_run_row(
    cx: &Cx,
    request: api::inform_mail_run_row::Request,
) -> Result<api::inform_mail_run_row::Response> {
    let body = request.body;
    let choice = body.choice.map(dto::approval_choice);
    let informed = inbound(cx).mail_informs.inform(&request.path.id, &body.note, &body.text, choice).await?;
    vault_act_outcome(informed, |outcome| api::inform_mail_run_row::Response200::new(outcome).into())
}

/// Takes the text Inform wrote out of the Vault note again, after an Approval (ADR 0081).
async fn undo_inform_mail_run_row(
    cx: &Cx,
    request: api::undo_inform_mail_run_row::Request,
) -> Result<api::undo_inform_mail_run_row::Response> {
    let choice = request.body.choice.map(dto::approval_choice);
    let undone = inbound(cx).mail_informs.undo(&request.path.id, choice).await?;
    vault_act_outcome(undone, |outcome| api::undo_inform_mail_run_row::Response200::new(outcome).into())
}

/// A new Session with the mail, and the saved draft, attached to its opening Message (ADR 0058).
async fn discuss_mail(cx: &Cx, request: api::discuss_mail::Request) -> Result<api::discuss_mail::Response> {
    Ok(match inbound(cx).mail_assist.discuss(&request.path.id).await {
        Ok(Some(session_id)) => match inbound(cx).sessions.get(&session_id).await? {
            Some(view) => api::discuss_mail::Response200::new(dto::session(&view)).into(),
            None => session_not_found()?,
        },
        Ok(None) => mail_not_found()?,
        Err(error) => mail_assist_refused(error)?,
    })
}

/// The task Extensions and their Syncs (ADR 0047): for each the settings, the projects at the Connector and the last Sync.
async fn get_syncs(cx: &Cx, _: api::get_syncs::Request) -> Result<api::get_syncs::Response> {
    let listed = inbound(cx).sync.list().await?;
    Ok(api::get_syncs::Response200::new(listed.iter().map(dto::sync).collect()).into())
}

fn extension_not_found<A>() -> Result<A> {
    problem(StatusCode::NOT_FOUND, "extension-not-found", None)
}

/// The user's answer to what the Extension reads and changes: the standing Approval for the Sync. Starts a Sync.
async fn connect_sync(cx: &Cx, request: api::connect_sync::Request) -> Result<api::connect_sync::Response> {
    let change = inbound(cx).sync.connect(&request.path.extension).await?;
    sync_change(change, |view| api::connect_sync::Response200::new(view).into())
}

async fn disconnect_sync(
    cx: &Cx,
    request: api::disconnect_sync::Request,
) -> Result<api::disconnect_sync::Response> {
    let view = inbound(cx).sync.disconnect(&request.path.extension).await?;
    sync_view(view, |view| api::disconnect_sync::Response200::new(view).into())
}

async fn save_sync_settings(
    cx: &Cx,
    request: api::save_sync_settings::Request,
) -> Result<api::save_sync_settings::Response> {
    let body = request.body;
    if !body.interval_minutes.validate() {
        return problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("intervalMinutes".into()));
    }
    let interval_minutes = body.interval_minutes.value as u32;
    let unkept = dto::unkept(&body);
    let saved =
        inbound(cx).sync.save(&request.path.extension, dto::kept(body), interval_minutes, unkept).await?;
    sync_change(saved, |view| api::save_sync_settings::Response200::new(view).into())
}

/// Stores the token for the Extension (ADR 0051). The answer is the view, which says only that a token is set.
/// The generated body derives Debug, so it is taken apart where it is read and never held whole.
async fn set_sync_token(
    cx: &Cx,
    api::set_sync_token::Request { path, body: SyncToken { token }, .. }: api::set_sync_token::Request,
) -> Result<api::set_sync_token::Response> {
    match inbound(cx).sync.set_token(&path.extension, &token).await? {
        SyncChange::Invalid => problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("token".into())),
        change => sync_change(change, |view| api::set_sync_token::Response200::new(view).into()),
    }
}

async fn remove_sync_token(
    cx: &Cx,
    request: api::remove_sync_token::Request,
) -> Result<api::remove_sync_token::Response> {
    let change = inbound(cx).sync.remove_token(&request.path.extension).await?;
    sync_change(change, |view| api::remove_sync_token::Response200::new(view).into())
}

async fn run_sync(cx: &Cx, request: api::run_sync::Request) -> Result<api::run_sync::Response> {
    let view = inbound(cx).sync.run_now(&request.path.extension).await?;
    sync_view(view, |view| api::run_sync::Response200::new(view).into())
}

fn sync_view<A>(view: Option<SyncView>, found: impl FnOnce(WireSyncView) -> A) -> Result<A> {
    Ok(match view {
        Some(view) => found(dto::sync(&view)),
        None => extension_not_found()?,
    })
}

fn sync_change<A>(change: SyncChange, saved: impl FnOnce(WireSyncView) -> A) -> Result<A> {
    Ok(match change {
        SyncChange::Saved(view) => saved(dto::sync(&view)),
        SyncChange::UnknownExtension => extension_not_found()?,
        SyncChange::NoToken => problem(StatusCode::CONFLICT, "no-token", None)?,
        SyncChange::NotConnected => problem(StatusCode::CONFLICT, "not-connected", None)?,
        SyncChange::Connected => problem(
            StatusCode::CONFLICT,
            "connected",
            Some("Disconnect before the token is replaced or removed.".into()),
        )?,
        SyncChange::ChoiceNeeded => problem(StatusCode::CONFLICT, "choice-needed", None)?,
        SyncChange::Invalid => {
            problem(StatusCode::BAD_REQUEST, "invalid-fields", Some("intervalMinutes".into()))?
        }
        SyncChange::InvalidAccount { key, reason } => {
            problem(StatusCode::BAD_REQUEST, "invalid-fields", Some(format!("{key}: {reason}")))?
        }
        SyncChange::AccountInUse => problem(StatusCode::CONFLICT, "account-in-use", None)?,
    })
}

/// The user's Vault (ADR 0037): the folder in use, where it comes from, and whether it exists now.
async fn get_vault(cx: &Cx, _: api::get_vault::Request) -> Result<api::get_vault::Response> {
    let view = inbound(cx).vault.vault().await?;
    Ok(api::get_vault::Response200::new(dto::vault(&view)).into())
}

/// Saves the Vault the user chose; it takes the place of the configured one. A blank path turns the Vault off.
async fn choose_vault(cx: &Cx, request: api::choose_vault::Request) -> Result<api::choose_vault::Response> {
    let body = request.body;
    Ok(match inbound(cx).vault.choose(&body.path, body.writable_folder.as_deref()).await? {
        VaultChange::Changed(view) => api::choose_vault::Response200::new(dto::vault(&view)).into(),
        VaultChange::Refused(VaultRefusal::NotAFolder) => problem(
            StatusCode::BAD_REQUEST,
            "vault-not-a-folder",
            Some("The path is not an existing folder on this machine".into()),
        )?,
        VaultChange::Refused(VaultRefusal::WritableFolder(rule)) => {
            problem(StatusCode::BAD_REQUEST, "vault-writable-folder", Some(rule.into()))?
        }
    })
}

/// Forgets the saved Vault, so the configured one is used again.
async fn forget_vault(cx: &Cx, _: api::forget_vault::Request) -> Result<api::forget_vault::Response> {
    let view = inbound(cx).vault.forget().await?;
    Ok(api::forget_vault::Response200::new(dto::vault(&view)).into())
}

/// The work handed to external agents (ADR 0103).
async fn list_delegations(
    cx: &Cx,
    _: api::list_delegations::Request,
) -> Result<api::list_delegations::Response> {
    let view = inbound(cx).delegations.view().await?;
    Ok(api::list_delegations::Response200::new(dto::delegations(&view)).into())
}

fn refused_delegation<T>(refusal: DelegationRefusal) -> Result<T> {
    let (status, code) = match refusal {
        DelegationRefusal::Off => (StatusCode::CONFLICT, "delegations-off"),
        DelegationRefusal::Agent => (StatusCode::BAD_REQUEST, "unknown-agent"),
        DelegationRefusal::Folder => (StatusCode::BAD_REQUEST, "unknown-folder"),
        DelegationRefusal::Brief => (StatusCode::BAD_REQUEST, "invalid-brief"),
        DelegationRefusal::NotFound => (StatusCode::NOT_FOUND, "delegation-not-found"),
        DelegationRefusal::NotADraft => (StatusCode::CONFLICT, "delegation-started"),
        DelegationRefusal::Active => (StatusCode::CONFLICT, "delegation-active"),
    };
    problem(status, code, None)
}

async fn get_delegation_progress(
    cx: &Cx,
    request: api::get_delegation_progress::Request,
) -> Result<api::get_delegation_progress::Response> {
    let progress = match uuid(&request.path.id).map(DelegationId) {
        Some(id) => inbound(cx).delegations.progress(id).await?,
        None => None,
    };
    match progress {
        Some(progress) => Ok(api::get_delegation_progress::Response200::new(dto::progress(progress)).into()),
        None => refused_delegation(DelegationRefusal::NotFound),
    }
}

async fn draft_delegation(
    cx: &Cx,
    request: api::draft_delegation::Request,
) -> Result<api::draft_delegation::Response> {
    match inbound(cx).delegations.propose(&request.body.brief, None).await? {
        Ok(draft) => Ok(api::draft_delegation::Response200::new(dto::delegation(&draft)).into()),
        Err(refusal) => refused_delegation(refusal),
    }
}

async fn start_delegation(
    cx: &Cx,
    request: api::start_delegation::Request,
) -> Result<api::start_delegation::Response> {
    let Some(id) = uuid(&request.path.id).map(DelegationId) else {
        return refused_delegation(DelegationRefusal::NotFound);
    };
    let body = request.body;
    match inbound(cx).delegations.start(id, &body.agent, &body.folder, &body.brief).await? {
        Ok(started) => Ok(api::start_delegation::Response200::new(dto::delegation(&started)).into()),
        Err(refusal) => refused_delegation(refusal),
    }
}

async fn stop_delegation(
    cx: &Cx,
    request: api::stop_delegation::Request,
) -> Result<api::stop_delegation::Response> {
    let Some(id) = uuid(&request.path.id).map(DelegationId) else {
        return refused_delegation(DelegationRefusal::NotFound);
    };
    match inbound(cx).delegations.stop(id).await? {
        Ok(stopped) => Ok(api::stop_delegation::Response200::new(dto::delegation(&stopped)).into()),
        Err(refusal) => refused_delegation(refusal),
    }
}

async fn delete_delegation(
    cx: &Cx,
    request: api::delete_delegation::Request,
) -> Result<api::delete_delegation::Response> {
    let Some(id) = uuid(&request.path.id).map(DelegationId) else {
        return refused_delegation(DelegationRefusal::NotFound);
    };
    match inbound(cx).delegations.delete(id).await? {
        Ok(()) => Ok(api::delete_delegation::Response204::new().into()),
        Err(refusal) => refused_delegation(refusal),
    }
}

/// Where Rounds stand, with the newest Latest developments (ADR 0040).
async fn get_rounds(cx: &Cx, _: api::get_rounds::Request) -> Result<api::get_rounds::Response> {
    let status = inbound(cx).rounds.status().await?;
    Ok(api::get_rounds::Response200::new(dto::round_status(&status)).into())
}

/// Runs a Round now. It ignores the switch, the interval and the quiet hours, and gives way to a turn.
async fn run_round(cx: &Cx, _: api::run_round::Request) -> Result<api::run_round::Response> {
    let run = inbound(cx).rounds.run().await?;
    Ok(api::run_round::Response200::new(dto::round_run(&run)).into())
}

/// The decisions the user has to make (ADR 0102).
async fn list_matters(cx: &Cx, _: api::list_matters::Request) -> Result<api::list_matters::Response> {
    let view = inbound(cx).matters.view().await?;
    Ok(api::list_matters::Response200::new(dto::matters(&view)).into())
}

/// What a change that did not happen answers.
fn matter_problem<A>(change: MatterChange) -> Result<A> {
    match change {
        MatterChange::Invalid => problem(StatusCode::BAD_REQUEST, "invalid-fields", None),
        MatterChange::WrongState => problem(StatusCode::CONFLICT, "matter-closed", None),
        MatterChange::Refused(why) => problem(StatusCode::CONFLICT, "matter-refused", Some(why)),
        MatterChange::Unknown | MatterChange::Changed(_) => {
            problem(StatusCode::NOT_FOUND, "matter-not-found", None)
        }
    }
}

async fn answer_matter(
    cx: &Cx,
    request: api::answer_matter::Request,
) -> Result<api::answer_matter::Response> {
    let Some(id) = uuid(&request.path.id).map(MatterId) else { return matter_problem(MatterChange::Unknown) };
    let Ok(option) = request.body.option.map(usize::try_from).transpose() else {
        return matter_problem(MatterChange::Invalid);
    };
    let body = request.body;
    let answer = MatterAnswer { option, text: body.text, message: body.message };
    let event =
        body.event.map(|event| MatterEvent { start: event.start, end: event.end, all_day: event.all_day });
    match inbound(cx).matters.answer(id, answer, event).await? {
        MatterChange::Changed(matter) => {
            Ok(api::answer_matter::Response200::new(dto::matter(&matter)).into())
        }
        refused => matter_problem(refused),
    }
}

async fn write_matter_message(
    cx: &Cx,
    request: api::write_matter_message::Request,
) -> Result<api::write_matter_message::Response> {
    let Some(id) = uuid(&request.path.id).map(MatterId) else { return matter_problem(MatterChange::Unknown) };
    let Ok(option) = usize::try_from(request.body.option) else {
        return matter_problem(MatterChange::Invalid);
    };
    match inbound(cx).matters.message(id, option, request.body.text.as_deref()).await? {
        Ok(text) => Ok(api::write_matter_message::Response200::new(MatterMessage { text }).into()),
        Err(refused) => matter_problem(refused),
    }
}

async fn dismiss_matter(
    cx: &Cx,
    request: api::dismiss_matter::Request,
) -> Result<api::dismiss_matter::Response> {
    let Some(id) = uuid(&request.path.id).map(MatterId) else { return matter_problem(MatterChange::Unknown) };
    match inbound(cx).matters.dismiss(id).await? {
        MatterChange::Changed(matter) => {
            Ok(api::dismiss_matter::Response200::new(dto::matter(&matter)).into())
        }
        refused => matter_problem(refused),
    }
}

async fn reopen_matter(
    cx: &Cx,
    request: api::reopen_matter::Request,
) -> Result<api::reopen_matter::Response> {
    let Some(id) = uuid(&request.path.id).map(MatterId) else { return matter_problem(MatterChange::Unknown) };
    match inbound(cx).matters.reopen(id).await? {
        MatterChange::Changed(matter) => {
            Ok(api::reopen_matter::Response200::new(dto::matter(&matter)).into())
        }
        refused => matter_problem(refused),
    }
}

/// Looks for decisions now. It ignores the switch, the interval and the quiet hours, and gives way to a turn.
async fn sweep_matters(cx: &Cx, _: api::sweep_matters::Request) -> Result<api::sweep_matters::Response> {
    let run = inbound(cx).matters.sweep().await?;
    Ok(api::sweep_matters::Response200::new(dto::matter_sweep_result(&run)).into())
}

fn approval_not_found<A>() -> Result<A> {
    problem(StatusCode::NOT_FOUND, "approval-not-found", None)
}

/// Only the first answer counts (ADR 0020). The reply to an answer streams over the ReplyStream and is stored.
async fn answer_approval(
    cx: &Cx,
    request: api::answer_approval::Request,
) -> Result<api::answer_approval::Response> {
    let Some(id) = uuid(&request.path.id.value).map(ApprovalId) else { return approval_not_found() };
    let ApprovalAnswer { choice, reason } = request.body;
    let choice = dto::approval_choice(choice);
    Ok(match inbound(cx).approvals.answer(id, choice, reason).await? {
        AnswerOutcome::Unknown => approval_not_found()?,
        AnswerOutcome::NotOffered => problem(
            StatusCode::BAD_REQUEST,
            "approval-choice-not-offered",
            Some(format!("The tool does not offer {}", choice.name())),
        )?,
        AnswerOutcome::Recorded(approval) => {
            api::answer_approval::Response200::new(dto::approval_decision(&approval)).into()
        }
        AnswerOutcome::Conflict(approval) => {
            api::answer_approval::Response409::new(dto::approval_decision(&approval)).into()
        }
    })
}

/// Requests waiting for an answer, oldest first, for a device that missed the APPROVAL_NEEDED event.
async fn list_pending_approvals(
    cx: &Cx,
    _: api::list_pending_approvals::Request,
) -> Result<api::list_pending_approvals::Response> {
    let pending = inbound(cx).approvals.pending().await?;
    Ok(api::list_pending_approvals::Response200::new(pending.iter().map(approval_request).collect()).into())
}

async fn list_standing_approvals(
    cx: &Cx,
    _: api::list_standing_approvals::Request,
) -> Result<api::list_standing_approvals::Response> {
    let standing = inbound(cx).approvals.standing_always().await?;
    Ok(api::list_standing_approvals::Response200::new(standing.iter().map(dto::standing_approval).collect())
        .into())
}

/// A revoke applies to the next call.
async fn revoke_standing_approval(
    cx: &Cx,
    request: api::revoke_standing_approval::Request,
) -> Result<api::revoke_standing_approval::Response> {
    let revoked = match uuid(&request.path.id.value) {
        Some(id) => inbound(cx).approvals.revoke(ApprovalId(id)).await?,
        None => None,
    };
    Ok(match revoked {
        Some(standing) => {
            api::revoke_standing_approval::Response200::new(dto::standing_approval(&standing)).into()
        }
        None => approval_not_found()?,
    })
}

/// Every Disclosure, newest first.
async fn list_disclosures(
    cx: &Cx,
    _: api::list_disclosures::Request,
) -> Result<api::list_disclosures::Response> {
    let disclosures = inbound(cx).approvals.disclosures().await?;
    Ok(api::list_disclosures::Response200::new(disclosures.iter().map(disclosure).collect()).into())
}

/// Erasing a Fact does not reach a Disclosure: the Connector still holds what it received.
async fn erase_disclosure(
    cx: &Cx,
    request: api::erase_disclosure::Request,
) -> Result<api::erase_disclosure::Response> {
    let erased = match uuid(&request.path.id) {
        Some(id) => inbound(cx).approvals.erase_disclosure(DisclosureId(id)).await?,
        None => None,
    };
    Ok(match erased {
        Some(erased) => api::erase_disclosure::Response200::new(disclosure(&erased)).into(),
        None => problem(StatusCode::NOT_FOUND, "disclosure-not-found", None)?,
    })
}

/// Every Blocked Call, newest first (ADR 0031).
async fn list_blocked_calls(
    cx: &Cx,
    _: api::list_blocked_calls::Request,
) -> Result<api::list_blocked_calls::Response> {
    let blocked = inbound(cx).approvals.blocked_calls().await?;
    Ok(api::list_blocked_calls::Response200::new(blocked.iter().map(dto::blocked_call).collect()).into())
}

async fn erase_blocked_calls(
    cx: &Cx,
    _: api::erase_blocked_calls::Request,
) -> Result<api::erase_blocked_calls::Response> {
    let erased = inbound(cx).approvals.erase_blocked_calls().await?;
    Ok(api::erase_blocked_calls::Response200::new(ErasedCount { erased: erased as i64 }).into())
}

/// Erase Everything (ADR 0041), confirmed in the client by the typed word. No model tool reaches this route.
async fn erase_everything(
    cx: &Cx,
    request: api::erase_everything::Request,
) -> Result<api::erase_everything::Response> {
    let body = request.body;
    let vault_notes = body.vault_notes.unwrap_or(false);
    Ok(match inbound(cx).erase.erase_everything(&body.confirmation, vault_notes).await? {
        EverythingErasure::Erased { data, notebook_files, vault_notes } => {
            api::erase_everything::Response200::new(ErasedEverything {
                sessions: data.sessions as i64,
                messages: data.messages as i64,
                facts: data.facts as i64,
                relations: data.relations as i64,
                disclosures: data.disclosures as i64,
                notebook_files: notebook_files as i64,
                vault_notes: vault_notes.erased as i64,
                vault_notes_kept: vault_notes.kept as i64,
            })
            .into()
        }
        EverythingErasure::NotConfirmed => problem(
            StatusCode::BAD_REQUEST,
            "not-confirmed",
            Some(format!("Type {ERASE_EVERYTHING_CONFIRMATION} to confirm. Nothing was erased")),
        )?,
    })
}
