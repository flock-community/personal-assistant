//! The bridge between the router and the endpoint code Wirespec generates: a request goes in as a `RawRequest` and is
//! read by the endpoint's `from_raw_request`; the answer is the endpoint's typed Response, written by its
//! `to_raw_response`. The generated `Handler` traits are not used: their futures are not Send (wirespec#803, issue 8).

use std::any::TypeId;
use std::collections::HashMap;

use pa_contract::Wire;
use pa_contract::endpoint::*;
use pa_contract::model::problem::Problem;
use pa_contract::wirespec::{BodySerializer, RawRequest, RawResponse, WirespecError};
use topcoat::Result;
use topcoat::context::Cx;
use topcoat::router::error::bad_request_at;
use topcoat::router::request::{Bytes, FromRequest, headers, method, uri};
use topcoat::router::response::{IntoResponse, Response};
use topcoat::router::{Body, StatusCode};

/// The Request of one endpoint, read from a `RawRequest` by the endpoint's generated code.
pub(super) trait Contracted: Sized {
    fn from_raw(raw: RawRequest) -> Result<Self, WirespecError>;
}

/// The Response of one endpoint, written to a `RawResponse` by the endpoint's generated code.
pub(super) trait Answer: Sized {
    fn to_raw(self, wire: Wire) -> RawResponse;
    fn from_raw(raw: RawResponse) -> Result<Self, WirespecError>;
}

macro_rules! endpoints {
    ($($module:ident::$endpoint:ident),* $(,)?) => {$(
        impl Contracted for $module::Request {
            fn from_raw(raw: RawRequest) -> Result<Self, WirespecError> {
                $module::$endpoint::from_raw_request(&Wire::by_content_type(&raw.headers), raw)
            }
        }

        impl Answer for $module::Response {
            fn to_raw(self, wire: Wire) -> RawResponse {
                $module::$endpoint::to_raw_response(&wire, self)
            }

            fn from_raw(raw: RawResponse) -> Result<Self, WirespecError> {
                $module::$endpoint::from_raw_response(&Wire::by_content_type(&raw.headers), raw)
            }
        }
    )*};
}

endpoints! {
    add_ics_calendar::AddIcsCalendar, add_relation_address::AddRelationAddress, answer_approval::AnswerApproval,
    apply_mail_run_row::ApplyMailRunRow, archive_mail::ArchiveMail, archive_project::ArchiveProject,
    assign_task::AssignTask, cancel_reply::CancelReply, check_mail::CheckMail, choose_vault::ChooseVault,
    close_mail_run_row::CloseMailRunRow, close_session::CloseSession, connect_sync::ConnectSync,
    create_calendar::CreateCalendar, create_event::CreateEvent, create_project::CreateProject,
    create_subtask::CreateSubtask, create_task::CreateTask, delete_calendar::DeleteCalendar,
    delete_event::DeleteEvent, delete_mail_draft::DeleteMailDraft, delete_project::DeleteProject,
    delete_subtask::DeleteSubtask, delete_task::DeleteTask, disconnect_sync::DisconnectSync,
    discuss_mail::DiscussMail, dismiss_replaced::DismissReplaced,
    dismiss_replaced_subtask::DismissReplacedSubtask, edit_calendar::EditCalendar, edit_event::EditEvent,
    edit_project::EditProject, edit_subtask::EditSubtask, edit_task::EditTask,
    erase_blocked_calls::EraseBlockedCalls, erase_disclosure::EraseDisclosure,
    erase_everything::EraseEverything, erase_facts::EraseFacts, erase_relation::EraseRelation,
    find_facts::FindFacts, forget_vault::ForgetVault, get_assistant::GetAssistant,
    get_attachment::GetAttachment, get_audit::GetAudit, get_calendar::GetCalendar, get_feature::GetFeature,
    get_feature_media::GetFeatureMedia, get_features::GetFeatures, get_harness::GetHarness, get_mail::GetMail,
    get_mail_assist::GetMailAssist, get_mail_run::GetMailRun, get_model_health::GetModelHealth,
    get_modes::GetModes, get_notebook::GetNotebook, get_rounds::GetRounds, get_session::GetSession,
    get_syncs::GetSyncs, get_transcription::GetTranscription, get_vault::GetVault,
    inform_mail_run_row::InformMailRunRow, install_transcription::InstallTranscription,
    list_archived_tasks::ListArchivedTasks, list_blocked_calls::ListBlockedCalls,
    list_calendars::ListCalendars, list_disclosures::ListDisclosures, list_ics_calendars::ListIcsCalendars,
    list_mail::ListMail, list_mail_drafts::ListMailDrafts, list_mail_labels::ListMailLabels,
    list_models::ListModels, list_pending_approvals::ListPendingApprovals, list_projects::ListProjects,
    list_relations::ListRelations, list_sessions::ListSessions,
    list_standing_approvals::ListStandingApprovals, list_subtasks::ListSubtasks, list_tasks::ListTasks,
    move_project::MoveProject, move_subtask::MoveSubtask, move_task::MoveTask,
    open_reply_stream::OpenReplyStream, open_session::OpenSession,
    post_messages::PostMessages, post_transcription::PostTranscription, post_voice_note::PostVoiceNote,
    propose_mail_act::ProposeMailAct, related_mail_pages::RelatedMailPages, relation_facts::RelationFacts,
    remove_feature_secret::RemoveFeatureSecret, remove_ics_calendar::RemoveIcsCalendar,
    remove_relation_address::RemoveRelationAddress, remove_session_mail::RemoveSessionMail,
    remove_speech_model::RemoveSpeechModel, remove_sync_token::RemoveSyncToken,
    rename_assistant::RenameAssistant, rename_relation::RenameRelation, report_spam::ReportSpam,
    reset_harness::ResetHarness, retry_reply::RetryReply, revise_mail_draft::ReviseMailDraft,
    revoke_standing_approval::RevokeStandingApproval, run_feature_action::RunFeatureAction,
    run_mail_inbox::RunMailInbox, run_round::RunRound, run_sync::RunSync,
    save_feature_settings::SaveFeatureSettings, save_harness::SaveHarness, save_mail_draft::SaveMailDraft,
    save_modes::SaveModes, save_sync_settings::SaveSyncSettings, set_feature_secret::SetFeatureSecret,
    set_subtask_done::SetSubtaskDone, set_sync_token::SetSyncToken, set_task_done::SetTaskDone,
    summarize_mail::SummarizeMail, switch_feature::SwitchFeature, switch_model::SwitchModel,
    unarchive_mail::UnarchiveMail, undo_inform_mail_run_row::UndoInformMailRunRow,
    undo_mail_run_row::UndoMailRunRow, unreport_spam::UnreportSpam, upload_attachment::UploadAttachment,
}

/// The request as the generated code reads it: path segments as they came, still percent-encoded, every header and
/// query parameter, and the body whatever its `Content-Type`. The React client posts JSON with fetch's default
/// `text/plain`; a page of another origin is refused by `TrustedOrigins`, not by the media type.
pub(super) struct Raw(pub RawRequest);

impl FromRequest for Raw {
    async fn from_request(cx: &Cx, body: Body) -> Result<Self> {
        let bytes = Bytes::from_request(cx, body).await?;
        let uri = uri(cx);
        let mut queries: HashMap<String, Vec<String>> = HashMap::new();
        for (name, value) in form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes()) {
            queries.entry(name.into_owned()).or_default().push(value.into_owned());
        }
        let mut header_values: HashMap<String, Vec<String>> = HashMap::new();
        for (name, value) in headers(cx) {
            if let Ok(value) = value.to_str() {
                header_values.entry(name.as_str().to_string()).or_default().push(value.trim().to_string());
            }
        }
        Ok(Self(RawRequest {
            method: method(cx).as_str().to_string(),
            path: uri.path().split('/').filter(|segment| !segment.is_empty()).map(str::to_string).collect(),
            queries,
            headers: header_values,
            body: Some(bytes.to_vec()),
        }))
    }
}

/// The endpoint's typed Request. One the generated code cannot read is refused as the router refuses a body it cannot
/// read, so the `Problems` layer answers it as invalid-fields with the field: the path of the JSON value, or the
/// parameter's name.
pub(super) struct In<R>(pub R);

impl<R: Contracted + Send> FromRequest for In<R> {
    async fn from_request(cx: &Cx, body: Body) -> Result<Self> {
        let Raw(raw) = Raw::from_request(cx, body).await?;
        read(raw).map(Self)
    }
}

pub(super) fn read<R: Contracted>(raw: RawRequest) -> Result<R> {
    R::from_raw(raw).map_err(|error| {
        let field = match &error {
            WirespecError::Deserialization(field) => field.clone(),
            WirespecError::MissingParameter(name) => name.clone(),
            WirespecError::MissingBody => "body".to_string(),
            other => other.to_string(),
        };
        bad_request_at(field, error.to_string()).into()
    })
}

/// The endpoint's typed Response, as the router answers it, in the content type the request accepts. A Bytes body
/// declares a `Content-Type` of its own, which stays.
pub(super) struct Out<A>(pub A);

impl<A: Answer> IntoResponse for Out<A> {
    fn into_response(self, cx: &Cx) -> Result<Response> {
        let accept = headers(cx).get_all("accept").iter().filter_map(|value| value.to_str().ok());
        let wire = Wire::resolve(accept);
        let raw = self.0.to_raw(wire);
        let mut response = Response::builder().status(u16::try_from(raw.status_code)?);
        let typed = raw.headers.keys().any(|name| name.eq_ignore_ascii_case("content-type"));
        for (name, values) in raw.headers {
            for value in values {
                response = response.header(&name, value);
            }
        }
        if raw.body.is_some() && !typed {
            response = response.header("Content-Type", wire.content_type());
        }
        Ok(response.body(raw.body.map_or_else(Body::empty, Body::from))?)
    }
}

/// The endpoint's Response for a Problem at `status`. A status the contract does not declare for the endpoint is an
/// error of the backend: the `Problems` layer logs it and answers the Problem all the same.
pub(super) fn problem<A: Answer>(status: StatusCode, code: &str, description: Option<String>) -> Result<A> {
    let body = Problem { code: code.to_string(), description };
    let raw = RawResponse {
        status_code: status.as_u16().into(),
        headers: HashMap::new(),
        body: Some(Wire::Json.serialize_body(&body, TypeId::of::<Problem>())),
    };
    A::from_raw(raw).map_err(|_| Undeclared(status, body).into())
}

#[derive(Debug, thiserror::Error)]
#[error("the contract declares no {0} with a Problem for this endpoint")]
pub(super) struct Undeclared(pub StatusCode, pub Problem);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_problem_at_a_declared_status_is_the_endpoints_response() {
        let found: Result<get_session::Response> = problem(StatusCode::NOT_FOUND, "session-not-found", None);

        assert!(matches!(found, Ok(get_session::Response::Response404(_))));
    }

    #[test]
    fn a_problem_at_a_status_the_endpoint_does_not_declare_is_an_error_that_keeps_it() {
        let found: Result<get_session::Response> = problem(StatusCode::CONFLICT, "session-closed", None);

        let error = found.err().unwrap();
        let Undeclared(status, problem) = error.downcast_ref::<Undeclared>().unwrap();
        assert_eq!((*status, problem.code.as_str()), (StatusCode::CONFLICT, "session-closed"));
    }
}
