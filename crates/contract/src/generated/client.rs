pub mod post_messages_client;
pub mod upload_attachment_client;
pub mod get_attachment_client;
pub mod post_voice_note_client;
pub mod post_transcription_client;
pub mod open_session_client;
pub mod list_sessions_client;
pub mod get_session_client;
pub mod close_session_client;
pub mod remove_session_mail_client;
pub mod retry_reply_client;
pub mod cancel_reply_client;
pub mod get_notebook_client;
pub mod get_audit_client;
pub mod get_assistant_client;
pub mod rename_assistant_client;
pub mod get_modes_client;
pub mod save_modes_client;
pub mod get_model_health_client;
pub mod list_models_client;
pub mod switch_model_client;
pub mod get_harness_client;
pub mod save_harness_client;
pub mod reset_harness_client;
pub mod get_transcription_client;
pub mod install_transcription_client;
pub mod remove_speech_model_client;
pub mod get_calendar_client;
pub mod list_calendars_client;
pub mod create_calendar_client;
pub mod edit_calendar_client;
pub mod delete_calendar_client;
pub mod create_event_client;
pub mod edit_event_client;
pub mod delete_event_client;
pub mod list_ics_calendars_client;
pub mod add_ics_calendar_client;
pub mod remove_ics_calendar_client;
pub mod list_mail_labels_client;
pub mod list_mail_client;
pub mod list_mail_drafts_client;
pub mod get_mail_client;
pub mod related_mail_pages_client;
pub mod get_mail_assist_client;
pub mod summarize_mail_client;
pub mod check_mail_client;
pub mod revise_mail_draft_client;
pub mod save_mail_draft_client;
pub mod delete_mail_draft_client;
pub mod propose_mail_act_client;
pub mod archive_mail_client;
pub mod unarchive_mail_client;
pub mod report_spam_client;
pub mod unreport_spam_client;
pub mod run_mail_inbox_client;
pub mod get_mail_run_client;
pub mod close_mail_run_row_client;
pub mod apply_mail_run_row_client;
pub mod undo_mail_run_row_client;
pub mod inform_mail_run_row_client;
pub mod undo_inform_mail_run_row_client;
pub mod discuss_mail_client;
pub mod get_vault_client;
pub mod choose_vault_client;
pub mod forget_vault_client;
pub mod get_syncs_client;
pub mod connect_sync_client;
pub mod disconnect_sync_client;
pub mod save_sync_settings_client;
pub mod set_sync_token_client;
pub mod remove_sync_token_client;
pub mod run_sync_client;
pub mod get_features_client;
pub mod get_feature_client;
pub mod switch_feature_client;
pub mod save_feature_settings_client;
pub mod set_feature_secret_client;
pub mod remove_feature_secret_client;
pub mod run_feature_action_client;
pub mod get_feature_media_client;
pub mod get_rounds_client;
pub mod run_round_client;
pub mod open_reply_stream_client;
pub mod answer_approval_client;
pub mod list_pending_approvals_client;
pub mod list_standing_approvals_client;
pub mod revoke_standing_approval_client;
pub mod list_disclosures_client;
pub mod erase_disclosure_client;
pub mod find_facts_client;
pub mod erase_facts_client;
pub mod erase_everything_client;
pub mod list_blocked_calls_client;
pub mod erase_blocked_calls_client;
pub mod list_relations_client;
pub mod relation_facts_client;
pub mod erase_relation_client;
pub mod rename_relation_client;
pub mod add_relation_address_client;
pub mod remove_relation_address_client;
pub mod list_projects_client;
pub mod create_project_client;
pub mod edit_project_client;
pub mod delete_project_client;
pub mod archive_project_client;
pub mod move_project_client;
pub mod list_tasks_client;
pub mod list_archived_tasks_client;
pub mod create_task_client;
pub mod edit_task_client;
pub mod dismiss_replaced_client;
pub mod delete_task_client;
pub mod set_task_done_client;
pub mod move_task_client;
pub mod assign_task_client;
pub mod list_subtasks_client;
pub mod create_subtask_client;
pub mod edit_subtask_client;
pub mod dismiss_replaced_subtask_client;
pub mod delete_subtask_client;
pub mod set_subtask_done_client;
pub mod move_subtask_client;
use super::wirespec::*;
use super::model::send_messages::SendMessages;
use super::model::send_messages_receipt::SendMessagesReceipt;
use super::model::problem::Problem;
use super::model::attachment_id::AttachmentId;
use super::model::attachment::Attachment;
use super::model::message_id::MessageId;
use super::model::instant::Instant;
use super::model::voice_note_receipt::VoiceNoteReceipt;
use super::model::transcript::Transcript;
use super::model::open_session_request::OpenSessionRequest;
use super::model::session::Session;
use super::model::session_summary::SessionSummary;
use super::model::session_id::SessionId;
use super::model::retry_request::RetryRequest;
use super::model::notebook::Notebook;
use super::model::audit_export::AuditExport;
use super::model::assistant_name::AssistantName;
use super::model::mode_catalog::ModeCatalog;
use super::model::mode_catalog_input::ModeCatalogInput;
use super::model::model_health::ModelHealth;
use super::model::model_list::ModelList;
use super::model::model_choice::ModelChoice;
use super::model::harness_view::HarnessView;
use super::model::harness_settings::HarnessSettings;
use super::model::transcription_view::TranscriptionView;
use super::model::calendar::Calendar;
use super::model::calendar_info::CalendarInfo;
use super::model::calendar_draft::CalendarDraft;
use super::model::event_draft::EventDraft;
use super::model::calendar_event::CalendarEvent;
use super::model::ics_calendar::IcsCalendar;
use super::model::ics_calendar_draft::IcsCalendarDraft;
use super::model::mail_labels::MailLabels;
use super::model::mail_list::MailList;
use super::model::mail_message::MailMessage;
use super::model::related_pages::RelatedPages;
use super::model::mail_assist::MailAssist;
use super::model::mail_summary_text::MailSummaryText;
use super::model::mail_verdict_view::MailVerdictView;
use super::model::draft_revision_request::DraftRevisionRequest;
use super::model::draft_revision::DraftRevision;
use super::model::mail_draft_body::MailDraftBody;
use super::model::mail_draft::MailDraft;
use super::model::mail_proposal::MailProposal;
use super::model::mail_act_answer::MailActAnswer;
use super::model::mail_act_outcome::MailActOutcome;
use super::model::mail_run_report::MailRunReport;
use super::model::mail_run_close_request::MailRunCloseRequest;
use super::model::mail_run_apply_request::MailRunApplyRequest;
use super::model::mail_run_inform_request::MailRunInformRequest;
use super::model::vault_setting::VaultSetting;
use super::model::vault_choice::VaultChoice;
use super::model::sync_view::SyncView;
use super::model::sync_settings::SyncSettings;
use super::model::sync_token::SyncToken;
use super::model::feature_view::FeatureView;
use super::model::feature_switch::FeatureSwitch;
use super::model::feature_problem::FeatureProblem;
use super::model::feature_settings::FeatureSettings;
use super::model::feature_secret::FeatureSecret;
use super::model::feature_action_request::FeatureActionRequest;
use super::model::round_status::RoundStatus;
use super::model::round_run_result::RoundRunResult;
use super::model::approval_id::ApprovalId;
use super::model::approval_answer::ApprovalAnswer;
use super::model::approval_decision::ApprovalDecision;
use super::model::approval_request::ApprovalRequest;
use super::model::standing_approval::StandingApproval;
use super::model::disclosure::Disclosure;
use super::model::find_facts_request::FindFactsRequest;
use super::model::erasable_fact::ErasableFact;
use super::model::erase_facts_request::EraseFactsRequest;
use super::model::erased_facts::ErasedFacts;
use super::model::erase_everything_request::EraseEverythingRequest;
use super::model::erased_everything::ErasedEverything;
use super::model::blocked_call::BlockedCall;
use super::model::erased_count::ErasedCount;
use super::model::relation_summary::RelationSummary;
use super::model::relation_name::RelationName;
use super::model::renamed_relation::RenamedRelation;
use super::model::project::Project;
use super::model::project_draft::ProjectDraft;
use super::model::project_archived::ProjectArchived;
use super::model::position::Position;
use super::model::task::Task;
use super::model::task_draft::TaskDraft;
use super::model::task_change::TaskChange;
use super::model::task_done::TaskDone;
use super::model::task_project::TaskProject;
use super::model::subtask::Subtask;
use super::endpoint::post_messages;
use post_messages_client::PostMessagesClient;
use super::endpoint::upload_attachment;
use upload_attachment_client::UploadAttachmentClient;
use super::endpoint::get_attachment;
use get_attachment_client::GetAttachmentClient;
use super::endpoint::post_voice_note;
use post_voice_note_client::PostVoiceNoteClient;
use super::endpoint::post_transcription;
use post_transcription_client::PostTranscriptionClient;
use super::endpoint::open_session;
use open_session_client::OpenSessionClient;
use super::endpoint::list_sessions;
use list_sessions_client::ListSessionsClient;
use super::endpoint::get_session;
use get_session_client::GetSessionClient;
use super::endpoint::close_session;
use close_session_client::CloseSessionClient;
use super::endpoint::remove_session_mail;
use remove_session_mail_client::RemoveSessionMailClient;
use super::endpoint::retry_reply;
use retry_reply_client::RetryReplyClient;
use super::endpoint::cancel_reply;
use cancel_reply_client::CancelReplyClient;
use super::endpoint::get_notebook;
use get_notebook_client::GetNotebookClient;
use super::endpoint::get_audit;
use get_audit_client::GetAuditClient;
use super::endpoint::get_assistant;
use get_assistant_client::GetAssistantClient;
use super::endpoint::rename_assistant;
use rename_assistant_client::RenameAssistantClient;
use super::endpoint::get_modes;
use get_modes_client::GetModesClient;
use super::endpoint::save_modes;
use save_modes_client::SaveModesClient;
use super::endpoint::get_model_health;
use get_model_health_client::GetModelHealthClient;
use super::endpoint::list_models;
use list_models_client::ListModelsClient;
use super::endpoint::switch_model;
use switch_model_client::SwitchModelClient;
use super::endpoint::get_harness;
use get_harness_client::GetHarnessClient;
use super::endpoint::save_harness;
use save_harness_client::SaveHarnessClient;
use super::endpoint::reset_harness;
use reset_harness_client::ResetHarnessClient;
use super::endpoint::get_transcription;
use get_transcription_client::GetTranscriptionClient;
use super::endpoint::install_transcription;
use install_transcription_client::InstallTranscriptionClient;
use super::endpoint::remove_speech_model;
use remove_speech_model_client::RemoveSpeechModelClient;
use super::endpoint::get_calendar;
use get_calendar_client::GetCalendarClient;
use super::endpoint::list_calendars;
use list_calendars_client::ListCalendarsClient;
use super::endpoint::create_calendar;
use create_calendar_client::CreateCalendarClient;
use super::endpoint::edit_calendar;
use edit_calendar_client::EditCalendarClient;
use super::endpoint::delete_calendar;
use delete_calendar_client::DeleteCalendarClient;
use super::endpoint::create_event;
use create_event_client::CreateEventClient;
use super::endpoint::edit_event;
use edit_event_client::EditEventClient;
use super::endpoint::delete_event;
use delete_event_client::DeleteEventClient;
use super::endpoint::list_ics_calendars;
use list_ics_calendars_client::ListIcsCalendarsClient;
use super::endpoint::add_ics_calendar;
use add_ics_calendar_client::AddIcsCalendarClient;
use super::endpoint::remove_ics_calendar;
use remove_ics_calendar_client::RemoveIcsCalendarClient;
use super::endpoint::list_mail_labels;
use list_mail_labels_client::ListMailLabelsClient;
use super::endpoint::list_mail;
use list_mail_client::ListMailClient;
use super::endpoint::list_mail_drafts;
use list_mail_drafts_client::ListMailDraftsClient;
use super::endpoint::get_mail;
use get_mail_client::GetMailClient;
use super::endpoint::related_mail_pages;
use related_mail_pages_client::RelatedMailPagesClient;
use super::endpoint::get_mail_assist;
use get_mail_assist_client::GetMailAssistClient;
use super::endpoint::summarize_mail;
use summarize_mail_client::SummarizeMailClient;
use super::endpoint::check_mail;
use check_mail_client::CheckMailClient;
use super::endpoint::revise_mail_draft;
use revise_mail_draft_client::ReviseMailDraftClient;
use super::endpoint::save_mail_draft;
use save_mail_draft_client::SaveMailDraftClient;
use super::endpoint::delete_mail_draft;
use delete_mail_draft_client::DeleteMailDraftClient;
use super::endpoint::propose_mail_act;
use propose_mail_act_client::ProposeMailActClient;
use super::endpoint::archive_mail;
use archive_mail_client::ArchiveMailClient;
use super::endpoint::unarchive_mail;
use unarchive_mail_client::UnarchiveMailClient;
use super::endpoint::report_spam;
use report_spam_client::ReportSpamClient;
use super::endpoint::unreport_spam;
use unreport_spam_client::UnreportSpamClient;
use super::endpoint::run_mail_inbox;
use run_mail_inbox_client::RunMailInboxClient;
use super::endpoint::get_mail_run;
use get_mail_run_client::GetMailRunClient;
use super::endpoint::close_mail_run_row;
use close_mail_run_row_client::CloseMailRunRowClient;
use super::endpoint::apply_mail_run_row;
use apply_mail_run_row_client::ApplyMailRunRowClient;
use super::endpoint::undo_mail_run_row;
use undo_mail_run_row_client::UndoMailRunRowClient;
use super::endpoint::inform_mail_run_row;
use inform_mail_run_row_client::InformMailRunRowClient;
use super::endpoint::undo_inform_mail_run_row;
use undo_inform_mail_run_row_client::UndoInformMailRunRowClient;
use super::endpoint::discuss_mail;
use discuss_mail_client::DiscussMailClient;
use super::endpoint::get_vault;
use get_vault_client::GetVaultClient;
use super::endpoint::choose_vault;
use choose_vault_client::ChooseVaultClient;
use super::endpoint::forget_vault;
use forget_vault_client::ForgetVaultClient;
use super::endpoint::get_syncs;
use get_syncs_client::GetSyncsClient;
use super::endpoint::connect_sync;
use connect_sync_client::ConnectSyncClient;
use super::endpoint::disconnect_sync;
use disconnect_sync_client::DisconnectSyncClient;
use super::endpoint::save_sync_settings;
use save_sync_settings_client::SaveSyncSettingsClient;
use super::endpoint::set_sync_token;
use set_sync_token_client::SetSyncTokenClient;
use super::endpoint::remove_sync_token;
use remove_sync_token_client::RemoveSyncTokenClient;
use super::endpoint::run_sync;
use run_sync_client::RunSyncClient;
use super::endpoint::get_features;
use get_features_client::GetFeaturesClient;
use super::endpoint::get_feature;
use get_feature_client::GetFeatureClient;
use super::endpoint::switch_feature;
use switch_feature_client::SwitchFeatureClient;
use super::endpoint::save_feature_settings;
use save_feature_settings_client::SaveFeatureSettingsClient;
use super::endpoint::set_feature_secret;
use set_feature_secret_client::SetFeatureSecretClient;
use super::endpoint::remove_feature_secret;
use remove_feature_secret_client::RemoveFeatureSecretClient;
use super::endpoint::run_feature_action;
use run_feature_action_client::RunFeatureActionClient;
use super::endpoint::get_feature_media;
use get_feature_media_client::GetFeatureMediaClient;
use super::endpoint::get_rounds;
use get_rounds_client::GetRoundsClient;
use super::endpoint::run_round;
use run_round_client::RunRoundClient;
use super::endpoint::open_reply_stream;
use open_reply_stream_client::OpenReplyStreamClient;
use super::endpoint::answer_approval;
use answer_approval_client::AnswerApprovalClient;
use super::endpoint::list_pending_approvals;
use list_pending_approvals_client::ListPendingApprovalsClient;
use super::endpoint::list_standing_approvals;
use list_standing_approvals_client::ListStandingApprovalsClient;
use super::endpoint::revoke_standing_approval;
use revoke_standing_approval_client::RevokeStandingApprovalClient;
use super::endpoint::list_disclosures;
use list_disclosures_client::ListDisclosuresClient;
use super::endpoint::erase_disclosure;
use erase_disclosure_client::EraseDisclosureClient;
use super::endpoint::find_facts;
use find_facts_client::FindFactsClient;
use super::endpoint::erase_facts;
use erase_facts_client::EraseFactsClient;
use super::endpoint::erase_everything;
use erase_everything_client::EraseEverythingClient;
use super::endpoint::list_blocked_calls;
use list_blocked_calls_client::ListBlockedCallsClient;
use super::endpoint::erase_blocked_calls;
use erase_blocked_calls_client::EraseBlockedCallsClient;
use super::endpoint::list_relations;
use list_relations_client::ListRelationsClient;
use super::endpoint::relation_facts;
use relation_facts_client::RelationFactsClient;
use super::endpoint::erase_relation;
use erase_relation_client::EraseRelationClient;
use super::endpoint::rename_relation;
use rename_relation_client::RenameRelationClient;
use super::endpoint::add_relation_address;
use add_relation_address_client::AddRelationAddressClient;
use super::endpoint::remove_relation_address;
use remove_relation_address_client::RemoveRelationAddressClient;
use super::endpoint::list_projects;
use list_projects_client::ListProjectsClient;
use super::endpoint::create_project;
use create_project_client::CreateProjectClient;
use super::endpoint::edit_project;
use edit_project_client::EditProjectClient;
use super::endpoint::delete_project;
use delete_project_client::DeleteProjectClient;
use super::endpoint::archive_project;
use archive_project_client::ArchiveProjectClient;
use super::endpoint::move_project;
use move_project_client::MoveProjectClient;
use super::endpoint::list_tasks;
use list_tasks_client::ListTasksClient;
use super::endpoint::list_archived_tasks;
use list_archived_tasks_client::ListArchivedTasksClient;
use super::endpoint::create_task;
use create_task_client::CreateTaskClient;
use super::endpoint::edit_task;
use edit_task_client::EditTaskClient;
use super::endpoint::dismiss_replaced;
use dismiss_replaced_client::DismissReplacedClient;
use super::endpoint::delete_task;
use delete_task_client::DeleteTaskClient;
use super::endpoint::set_task_done;
use set_task_done_client::SetTaskDoneClient;
use super::endpoint::move_task;
use move_task_client::MoveTaskClient;
use super::endpoint::assign_task;
use assign_task_client::AssignTaskClient;
use super::endpoint::list_subtasks;
use list_subtasks_client::ListSubtasksClient;
use super::endpoint::create_subtask;
use create_subtask_client::CreateSubtaskClient;
use super::endpoint::edit_subtask;
use edit_subtask_client::EditSubtaskClient;
use super::endpoint::dismiss_replaced_subtask;
use dismiss_replaced_subtask_client::DismissReplacedSubtaskClient;
use super::endpoint::delete_subtask;
use delete_subtask_client::DeleteSubtaskClient;
use super::endpoint::set_subtask_done;
use set_subtask_done_client::SetSubtaskDoneClient;
use super::endpoint::move_subtask;
use move_subtask_client::MoveSubtaskClient;

pub struct Client<S: Serialization, T: Transportation> {
    pub serialization: S,
    pub transportation: T,
}
impl<S: Serialization + Sync, T: Transportation + Sync> post_messages::PostMessages::Call for Client<S, T> {
    async fn post_messages(&self, body: SendMessages) -> Result<post_messages::Response, WirespecError> {
        PostMessagesClient { serialization: &self.serialization, transportation: &self.transportation }
            .post_messages(body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> upload_attachment::UploadAttachment::Call for Client<S, T> {
    async fn upload_attachment(&self, id: AttachmentId, attachment_name: String, content_type: Option<String>, body: Vec<u8>) -> Result<upload_attachment::Response, WirespecError> {
        UploadAttachmentClient { serialization: &self.serialization, transportation: &self.transportation }
            .upload_attachment(id, attachment_name, content_type, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_attachment::GetAttachment::Call for Client<S, T> {
    async fn get_attachment(&self, id: AttachmentId, range: Option<String>) -> Result<get_attachment::Response, WirespecError> {
        GetAttachmentClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_attachment(id, range).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> post_voice_note::PostVoiceNote::Call for Client<S, T> {
    async fn post_voice_note(&self, voice_note_id: MessageId, voice_note_authored_at: Instant, content_type: Option<String>, body: Vec<u8>) -> Result<post_voice_note::Response, WirespecError> {
        PostVoiceNoteClient { serialization: &self.serialization, transportation: &self.transportation }
            .post_voice_note(voice_note_id, voice_note_authored_at, content_type, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> post_transcription::PostTranscription::Call for Client<S, T> {
    async fn post_transcription(&self, content_type: Option<String>, body: Vec<u8>) -> Result<post_transcription::Response, WirespecError> {
        PostTranscriptionClient { serialization: &self.serialization, transportation: &self.transportation }
            .post_transcription(content_type, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> open_session::OpenSession::Call for Client<S, T> {
    async fn open_session(&self, body: OpenSessionRequest) -> Result<open_session::Response, WirespecError> {
        OpenSessionClient { serialization: &self.serialization, transportation: &self.transportation }
            .open_session(body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> list_sessions::ListSessions::Call for Client<S, T> {
    async fn list_sessions(&self) -> Result<list_sessions::Response, WirespecError> {
        ListSessionsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_sessions().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_session::GetSession::Call for Client<S, T> {
    async fn get_session(&self, id: SessionId) -> Result<get_session::Response, WirespecError> {
        GetSessionClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_session(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> close_session::CloseSession::Call for Client<S, T> {
    async fn close_session(&self, id: SessionId) -> Result<close_session::Response, WirespecError> {
        CloseSessionClient { serialization: &self.serialization, transportation: &self.transportation }
            .close_session(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> remove_session_mail::RemoveSessionMail::Call for Client<S, T> {
    async fn remove_session_mail(&self, id: SessionId) -> Result<remove_session_mail::Response, WirespecError> {
        RemoveSessionMailClient { serialization: &self.serialization, transportation: &self.transportation }
            .remove_session_mail(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> retry_reply::RetryReply::Call for Client<S, T> {
    async fn retry_reply(&self, id: SessionId, body: RetryRequest) -> Result<retry_reply::Response, WirespecError> {
        RetryReplyClient { serialization: &self.serialization, transportation: &self.transportation }
            .retry_reply(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> cancel_reply::CancelReply::Call for Client<S, T> {
    async fn cancel_reply(&self, id: SessionId) -> Result<cancel_reply::Response, WirespecError> {
        CancelReplyClient { serialization: &self.serialization, transportation: &self.transportation }
            .cancel_reply(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_notebook::GetNotebook::Call for Client<S, T> {
    async fn get_notebook(&self) -> Result<get_notebook::Response, WirespecError> {
        GetNotebookClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_notebook().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_audit::GetAudit::Call for Client<S, T> {
    async fn get_audit(&self) -> Result<get_audit::Response, WirespecError> {
        GetAuditClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_audit().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_assistant::GetAssistant::Call for Client<S, T> {
    async fn get_assistant(&self) -> Result<get_assistant::Response, WirespecError> {
        GetAssistantClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_assistant().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> rename_assistant::RenameAssistant::Call for Client<S, T> {
    async fn rename_assistant(&self, body: AssistantName) -> Result<rename_assistant::Response, WirespecError> {
        RenameAssistantClient { serialization: &self.serialization, transportation: &self.transportation }
            .rename_assistant(body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_modes::GetModes::Call for Client<S, T> {
    async fn get_modes(&self) -> Result<get_modes::Response, WirespecError> {
        GetModesClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_modes().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> save_modes::SaveModes::Call for Client<S, T> {
    async fn save_modes(&self, body: ModeCatalogInput) -> Result<save_modes::Response, WirespecError> {
        SaveModesClient { serialization: &self.serialization, transportation: &self.transportation }
            .save_modes(body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_model_health::GetModelHealth::Call for Client<S, T> {
    async fn get_model_health(&self) -> Result<get_model_health::Response, WirespecError> {
        GetModelHealthClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_model_health().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> list_models::ListModels::Call for Client<S, T> {
    async fn list_models(&self) -> Result<list_models::Response, WirespecError> {
        ListModelsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_models().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> switch_model::SwitchModel::Call for Client<S, T> {
    async fn switch_model(&self, body: ModelChoice) -> Result<switch_model::Response, WirespecError> {
        SwitchModelClient { serialization: &self.serialization, transportation: &self.transportation }
            .switch_model(body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_harness::GetHarness::Call for Client<S, T> {
    async fn get_harness(&self) -> Result<get_harness::Response, WirespecError> {
        GetHarnessClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_harness().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> save_harness::SaveHarness::Call for Client<S, T> {
    async fn save_harness(&self, body: HarnessSettings) -> Result<save_harness::Response, WirespecError> {
        SaveHarnessClient { serialization: &self.serialization, transportation: &self.transportation }
            .save_harness(body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> reset_harness::ResetHarness::Call for Client<S, T> {
    async fn reset_harness(&self) -> Result<reset_harness::Response, WirespecError> {
        ResetHarnessClient { serialization: &self.serialization, transportation: &self.transportation }
            .reset_harness().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_transcription::GetTranscription::Call for Client<S, T> {
    async fn get_transcription(&self) -> Result<get_transcription::Response, WirespecError> {
        GetTranscriptionClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_transcription().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> install_transcription::InstallTranscription::Call for Client<S, T> {
    async fn install_transcription(&self) -> Result<install_transcription::Response, WirespecError> {
        InstallTranscriptionClient { serialization: &self.serialization, transportation: &self.transportation }
            .install_transcription().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> remove_speech_model::RemoveSpeechModel::Call for Client<S, T> {
    async fn remove_speech_model(&self, name: String) -> Result<remove_speech_model::Response, WirespecError> {
        RemoveSpeechModelClient { serialization: &self.serialization, transportation: &self.transportation }
            .remove_speech_model(name).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_calendar::GetCalendar::Call for Client<S, T> {
    async fn get_calendar(&self, from: Option<String>, to: Option<String>) -> Result<get_calendar::Response, WirespecError> {
        GetCalendarClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_calendar(from, to).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> list_calendars::ListCalendars::Call for Client<S, T> {
    async fn list_calendars(&self) -> Result<list_calendars::Response, WirespecError> {
        ListCalendarsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_calendars().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> create_calendar::CreateCalendar::Call for Client<S, T> {
    async fn create_calendar(&self, body: CalendarDraft) -> Result<create_calendar::Response, WirespecError> {
        CreateCalendarClient { serialization: &self.serialization, transportation: &self.transportation }
            .create_calendar(body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> edit_calendar::EditCalendar::Call for Client<S, T> {
    async fn edit_calendar(&self, id: String, body: CalendarDraft) -> Result<edit_calendar::Response, WirespecError> {
        EditCalendarClient { serialization: &self.serialization, transportation: &self.transportation }
            .edit_calendar(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> delete_calendar::DeleteCalendar::Call for Client<S, T> {
    async fn delete_calendar(&self, id: String) -> Result<delete_calendar::Response, WirespecError> {
        DeleteCalendarClient { serialization: &self.serialization, transportation: &self.transportation }
            .delete_calendar(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> create_event::CreateEvent::Call for Client<S, T> {
    async fn create_event(&self, body: EventDraft) -> Result<create_event::Response, WirespecError> {
        CreateEventClient { serialization: &self.serialization, transportation: &self.transportation }
            .create_event(body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> edit_event::EditEvent::Call for Client<S, T> {
    async fn edit_event(&self, id: String, body: EventDraft) -> Result<edit_event::Response, WirespecError> {
        EditEventClient { serialization: &self.serialization, transportation: &self.transportation }
            .edit_event(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> delete_event::DeleteEvent::Call for Client<S, T> {
    async fn delete_event(&self, id: String) -> Result<delete_event::Response, WirespecError> {
        DeleteEventClient { serialization: &self.serialization, transportation: &self.transportation }
            .delete_event(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> list_ics_calendars::ListIcsCalendars::Call for Client<S, T> {
    async fn list_ics_calendars(&self) -> Result<list_ics_calendars::Response, WirespecError> {
        ListIcsCalendarsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_ics_calendars().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> add_ics_calendar::AddIcsCalendar::Call for Client<S, T> {
    async fn add_ics_calendar(&self, body: IcsCalendarDraft) -> Result<add_ics_calendar::Response, WirespecError> {
        AddIcsCalendarClient { serialization: &self.serialization, transportation: &self.transportation }
            .add_ics_calendar(body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> remove_ics_calendar::RemoveIcsCalendar::Call for Client<S, T> {
    async fn remove_ics_calendar(&self, id: String) -> Result<remove_ics_calendar::Response, WirespecError> {
        RemoveIcsCalendarClient { serialization: &self.serialization, transportation: &self.transportation }
            .remove_ics_calendar(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> list_mail_labels::ListMailLabels::Call for Client<S, T> {
    async fn list_mail_labels(&self) -> Result<list_mail_labels::Response, WirespecError> {
        ListMailLabelsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_mail_labels().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> list_mail::ListMail::Call for Client<S, T> {
    async fn list_mail(&self, q: Option<String>, after: Option<String>) -> Result<list_mail::Response, WirespecError> {
        ListMailClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_mail(q, after).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> list_mail_drafts::ListMailDrafts::Call for Client<S, T> {
    async fn list_mail_drafts(&self, after: Option<String>) -> Result<list_mail_drafts::Response, WirespecError> {
        ListMailDraftsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_mail_drafts(after).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_mail::GetMail::Call for Client<S, T> {
    async fn get_mail(&self, id: String) -> Result<get_mail::Response, WirespecError> {
        GetMailClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_mail(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> related_mail_pages::RelatedMailPages::Call for Client<S, T> {
    async fn related_mail_pages(&self, id: String) -> Result<related_mail_pages::Response, WirespecError> {
        RelatedMailPagesClient { serialization: &self.serialization, transportation: &self.transportation }
            .related_mail_pages(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_mail_assist::GetMailAssist::Call for Client<S, T> {
    async fn get_mail_assist(&self, id: String) -> Result<get_mail_assist::Response, WirespecError> {
        GetMailAssistClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_mail_assist(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> summarize_mail::SummarizeMail::Call for Client<S, T> {
    async fn summarize_mail(&self, id: String) -> Result<summarize_mail::Response, WirespecError> {
        SummarizeMailClient { serialization: &self.serialization, transportation: &self.transportation }
            .summarize_mail(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> check_mail::CheckMail::Call for Client<S, T> {
    async fn check_mail(&self, id: String) -> Result<check_mail::Response, WirespecError> {
        CheckMailClient { serialization: &self.serialization, transportation: &self.transportation }
            .check_mail(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> revise_mail_draft::ReviseMailDraft::Call for Client<S, T> {
    async fn revise_mail_draft(&self, id: String, body: DraftRevisionRequest) -> Result<revise_mail_draft::Response, WirespecError> {
        ReviseMailDraftClient { serialization: &self.serialization, transportation: &self.transportation }
            .revise_mail_draft(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> save_mail_draft::SaveMailDraft::Call for Client<S, T> {
    async fn save_mail_draft(&self, id: String, body: MailDraftBody) -> Result<save_mail_draft::Response, WirespecError> {
        SaveMailDraftClient { serialization: &self.serialization, transportation: &self.transportation }
            .save_mail_draft(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> delete_mail_draft::DeleteMailDraft::Call for Client<S, T> {
    async fn delete_mail_draft(&self, id: String) -> Result<delete_mail_draft::Response, WirespecError> {
        DeleteMailDraftClient { serialization: &self.serialization, transportation: &self.transportation }
            .delete_mail_draft(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> propose_mail_act::ProposeMailAct::Call for Client<S, T> {
    async fn propose_mail_act(&self, id: String) -> Result<propose_mail_act::Response, WirespecError> {
        ProposeMailActClient { serialization: &self.serialization, transportation: &self.transportation }
            .propose_mail_act(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> archive_mail::ArchiveMail::Call for Client<S, T> {
    async fn archive_mail(&self, id: String, body: MailActAnswer) -> Result<archive_mail::Response, WirespecError> {
        ArchiveMailClient { serialization: &self.serialization, transportation: &self.transportation }
            .archive_mail(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> unarchive_mail::UnarchiveMail::Call for Client<S, T> {
    async fn unarchive_mail(&self, id: String, body: MailActAnswer) -> Result<unarchive_mail::Response, WirespecError> {
        UnarchiveMailClient { serialization: &self.serialization, transportation: &self.transportation }
            .unarchive_mail(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> report_spam::ReportSpam::Call for Client<S, T> {
    async fn report_spam(&self, id: String, body: MailActAnswer) -> Result<report_spam::Response, WirespecError> {
        ReportSpamClient { serialization: &self.serialization, transportation: &self.transportation }
            .report_spam(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> unreport_spam::UnreportSpam::Call for Client<S, T> {
    async fn unreport_spam(&self, id: String, body: MailActAnswer) -> Result<unreport_spam::Response, WirespecError> {
        UnreportSpamClient { serialization: &self.serialization, transportation: &self.transportation }
            .unreport_spam(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> run_mail_inbox::RunMailInbox::Call for Client<S, T> {
    async fn run_mail_inbox(&self) -> Result<run_mail_inbox::Response, WirespecError> {
        RunMailInboxClient { serialization: &self.serialization, transportation: &self.transportation }
            .run_mail_inbox().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_mail_run::GetMailRun::Call for Client<S, T> {
    async fn get_mail_run(&self) -> Result<get_mail_run::Response, WirespecError> {
        GetMailRunClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_mail_run().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> close_mail_run_row::CloseMailRunRow::Call for Client<S, T> {
    async fn close_mail_run_row(&self, id: String, body: MailRunCloseRequest) -> Result<close_mail_run_row::Response, WirespecError> {
        CloseMailRunRowClient { serialization: &self.serialization, transportation: &self.transportation }
            .close_mail_run_row(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> apply_mail_run_row::ApplyMailRunRow::Call for Client<S, T> {
    async fn apply_mail_run_row(&self, id: String, body: MailRunApplyRequest) -> Result<apply_mail_run_row::Response, WirespecError> {
        ApplyMailRunRowClient { serialization: &self.serialization, transportation: &self.transportation }
            .apply_mail_run_row(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> undo_mail_run_row::UndoMailRunRow::Call for Client<S, T> {
    async fn undo_mail_run_row(&self, id: String) -> Result<undo_mail_run_row::Response, WirespecError> {
        UndoMailRunRowClient { serialization: &self.serialization, transportation: &self.transportation }
            .undo_mail_run_row(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> inform_mail_run_row::InformMailRunRow::Call for Client<S, T> {
    async fn inform_mail_run_row(&self, id: String, body: MailRunInformRequest) -> Result<inform_mail_run_row::Response, WirespecError> {
        InformMailRunRowClient { serialization: &self.serialization, transportation: &self.transportation }
            .inform_mail_run_row(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> undo_inform_mail_run_row::UndoInformMailRunRow::Call for Client<S, T> {
    async fn undo_inform_mail_run_row(&self, id: String, body: MailActAnswer) -> Result<undo_inform_mail_run_row::Response, WirespecError> {
        UndoInformMailRunRowClient { serialization: &self.serialization, transportation: &self.transportation }
            .undo_inform_mail_run_row(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> discuss_mail::DiscussMail::Call for Client<S, T> {
    async fn discuss_mail(&self, id: String) -> Result<discuss_mail::Response, WirespecError> {
        DiscussMailClient { serialization: &self.serialization, transportation: &self.transportation }
            .discuss_mail(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_vault::GetVault::Call for Client<S, T> {
    async fn get_vault(&self) -> Result<get_vault::Response, WirespecError> {
        GetVaultClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_vault().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> choose_vault::ChooseVault::Call for Client<S, T> {
    async fn choose_vault(&self, body: VaultChoice) -> Result<choose_vault::Response, WirespecError> {
        ChooseVaultClient { serialization: &self.serialization, transportation: &self.transportation }
            .choose_vault(body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> forget_vault::ForgetVault::Call for Client<S, T> {
    async fn forget_vault(&self) -> Result<forget_vault::Response, WirespecError> {
        ForgetVaultClient { serialization: &self.serialization, transportation: &self.transportation }
            .forget_vault().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_syncs::GetSyncs::Call for Client<S, T> {
    async fn get_syncs(&self) -> Result<get_syncs::Response, WirespecError> {
        GetSyncsClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_syncs().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> connect_sync::ConnectSync::Call for Client<S, T> {
    async fn connect_sync(&self, extension: String) -> Result<connect_sync::Response, WirespecError> {
        ConnectSyncClient { serialization: &self.serialization, transportation: &self.transportation }
            .connect_sync(extension).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> disconnect_sync::DisconnectSync::Call for Client<S, T> {
    async fn disconnect_sync(&self, extension: String) -> Result<disconnect_sync::Response, WirespecError> {
        DisconnectSyncClient { serialization: &self.serialization, transportation: &self.transportation }
            .disconnect_sync(extension).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> save_sync_settings::SaveSyncSettings::Call for Client<S, T> {
    async fn save_sync_settings(&self, extension: String, body: SyncSettings) -> Result<save_sync_settings::Response, WirespecError> {
        SaveSyncSettingsClient { serialization: &self.serialization, transportation: &self.transportation }
            .save_sync_settings(extension, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> set_sync_token::SetSyncToken::Call for Client<S, T> {
    async fn set_sync_token(&self, extension: String, body: SyncToken) -> Result<set_sync_token::Response, WirespecError> {
        SetSyncTokenClient { serialization: &self.serialization, transportation: &self.transportation }
            .set_sync_token(extension, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> remove_sync_token::RemoveSyncToken::Call for Client<S, T> {
    async fn remove_sync_token(&self, extension: String) -> Result<remove_sync_token::Response, WirespecError> {
        RemoveSyncTokenClient { serialization: &self.serialization, transportation: &self.transportation }
            .remove_sync_token(extension).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> run_sync::RunSync::Call for Client<S, T> {
    async fn run_sync(&self, extension: String) -> Result<run_sync::Response, WirespecError> {
        RunSyncClient { serialization: &self.serialization, transportation: &self.transportation }
            .run_sync(extension).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_features::GetFeatures::Call for Client<S, T> {
    async fn get_features(&self) -> Result<get_features::Response, WirespecError> {
        GetFeaturesClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_features().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_feature::GetFeature::Call for Client<S, T> {
    async fn get_feature(&self, id: String) -> Result<get_feature::Response, WirespecError> {
        GetFeatureClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_feature(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> switch_feature::SwitchFeature::Call for Client<S, T> {
    async fn switch_feature(&self, id: String, body: FeatureSwitch) -> Result<switch_feature::Response, WirespecError> {
        SwitchFeatureClient { serialization: &self.serialization, transportation: &self.transportation }
            .switch_feature(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> save_feature_settings::SaveFeatureSettings::Call for Client<S, T> {
    async fn save_feature_settings(&self, id: String, body: FeatureSettings) -> Result<save_feature_settings::Response, WirespecError> {
        SaveFeatureSettingsClient { serialization: &self.serialization, transportation: &self.transportation }
            .save_feature_settings(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> set_feature_secret::SetFeatureSecret::Call for Client<S, T> {
    async fn set_feature_secret(&self, id: String, key: String, body: FeatureSecret) -> Result<set_feature_secret::Response, WirespecError> {
        SetFeatureSecretClient { serialization: &self.serialization, transportation: &self.transportation }
            .set_feature_secret(id, key, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> remove_feature_secret::RemoveFeatureSecret::Call for Client<S, T> {
    async fn remove_feature_secret(&self, id: String, key: String) -> Result<remove_feature_secret::Response, WirespecError> {
        RemoveFeatureSecretClient { serialization: &self.serialization, transportation: &self.transportation }
            .remove_feature_secret(id, key).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> run_feature_action::RunFeatureAction::Call for Client<S, T> {
    async fn run_feature_action(&self, id: String, action: String, body: FeatureActionRequest) -> Result<run_feature_action::Response, WirespecError> {
        RunFeatureActionClient { serialization: &self.serialization, transportation: &self.transportation }
            .run_feature_action(id, action, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_feature_media::GetFeatureMedia::Call for Client<S, T> {
    async fn get_feature_media(&self, id: String, name: String) -> Result<get_feature_media::Response, WirespecError> {
        GetFeatureMediaClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_feature_media(id, name).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> get_rounds::GetRounds::Call for Client<S, T> {
    async fn get_rounds(&self) -> Result<get_rounds::Response, WirespecError> {
        GetRoundsClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_rounds().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> run_round::RunRound::Call for Client<S, T> {
    async fn run_round(&self) -> Result<run_round::Response, WirespecError> {
        RunRoundClient { serialization: &self.serialization, transportation: &self.transportation }
            .run_round().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> open_reply_stream::OpenReplyStream::Call for Client<S, T> {
    async fn open_reply_stream(&self, id: SessionId) -> Result<open_reply_stream::Response, WirespecError> {
        OpenReplyStreamClient { serialization: &self.serialization, transportation: &self.transportation }
            .open_reply_stream(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> answer_approval::AnswerApproval::Call for Client<S, T> {
    async fn answer_approval(&self, id: ApprovalId, body: ApprovalAnswer) -> Result<answer_approval::Response, WirespecError> {
        AnswerApprovalClient { serialization: &self.serialization, transportation: &self.transportation }
            .answer_approval(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> list_pending_approvals::ListPendingApprovals::Call for Client<S, T> {
    async fn list_pending_approvals(&self) -> Result<list_pending_approvals::Response, WirespecError> {
        ListPendingApprovalsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_pending_approvals().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> list_standing_approvals::ListStandingApprovals::Call for Client<S, T> {
    async fn list_standing_approvals(&self) -> Result<list_standing_approvals::Response, WirespecError> {
        ListStandingApprovalsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_standing_approvals().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> revoke_standing_approval::RevokeStandingApproval::Call for Client<S, T> {
    async fn revoke_standing_approval(&self, id: ApprovalId) -> Result<revoke_standing_approval::Response, WirespecError> {
        RevokeStandingApprovalClient { serialization: &self.serialization, transportation: &self.transportation }
            .revoke_standing_approval(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> list_disclosures::ListDisclosures::Call for Client<S, T> {
    async fn list_disclosures(&self) -> Result<list_disclosures::Response, WirespecError> {
        ListDisclosuresClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_disclosures().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> erase_disclosure::EraseDisclosure::Call for Client<S, T> {
    async fn erase_disclosure(&self, id: String) -> Result<erase_disclosure::Response, WirespecError> {
        EraseDisclosureClient { serialization: &self.serialization, transportation: &self.transportation }
            .erase_disclosure(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> find_facts::FindFacts::Call for Client<S, T> {
    async fn find_facts(&self, body: FindFactsRequest) -> Result<find_facts::Response, WirespecError> {
        FindFactsClient { serialization: &self.serialization, transportation: &self.transportation }
            .find_facts(body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> erase_facts::EraseFacts::Call for Client<S, T> {
    async fn erase_facts(&self, body: EraseFactsRequest) -> Result<erase_facts::Response, WirespecError> {
        EraseFactsClient { serialization: &self.serialization, transportation: &self.transportation }
            .erase_facts(body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> erase_everything::EraseEverything::Call for Client<S, T> {
    async fn erase_everything(&self, body: EraseEverythingRequest) -> Result<erase_everything::Response, WirespecError> {
        EraseEverythingClient { serialization: &self.serialization, transportation: &self.transportation }
            .erase_everything(body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> list_blocked_calls::ListBlockedCalls::Call for Client<S, T> {
    async fn list_blocked_calls(&self) -> Result<list_blocked_calls::Response, WirespecError> {
        ListBlockedCallsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_blocked_calls().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> erase_blocked_calls::EraseBlockedCalls::Call for Client<S, T> {
    async fn erase_blocked_calls(&self) -> Result<erase_blocked_calls::Response, WirespecError> {
        EraseBlockedCallsClient { serialization: &self.serialization, transportation: &self.transportation }
            .erase_blocked_calls().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> list_relations::ListRelations::Call for Client<S, T> {
    async fn list_relations(&self) -> Result<list_relations::Response, WirespecError> {
        ListRelationsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_relations().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> relation_facts::RelationFacts::Call for Client<S, T> {
    async fn relation_facts(&self, id: String) -> Result<relation_facts::Response, WirespecError> {
        RelationFactsClient { serialization: &self.serialization, transportation: &self.transportation }
            .relation_facts(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> erase_relation::EraseRelation::Call for Client<S, T> {
    async fn erase_relation(&self, id: String, body: EraseFactsRequest) -> Result<erase_relation::Response, WirespecError> {
        EraseRelationClient { serialization: &self.serialization, transportation: &self.transportation }
            .erase_relation(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> rename_relation::RenameRelation::Call for Client<S, T> {
    async fn rename_relation(&self, id: String, body: RelationName) -> Result<rename_relation::Response, WirespecError> {
        RenameRelationClient { serialization: &self.serialization, transportation: &self.transportation }
            .rename_relation(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> add_relation_address::AddRelationAddress::Call for Client<S, T> {
    async fn add_relation_address(&self, id: String, address: String) -> Result<add_relation_address::Response, WirespecError> {
        AddRelationAddressClient { serialization: &self.serialization, transportation: &self.transportation }
            .add_relation_address(id, address).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> remove_relation_address::RemoveRelationAddress::Call for Client<S, T> {
    async fn remove_relation_address(&self, id: String, address: String) -> Result<remove_relation_address::Response, WirespecError> {
        RemoveRelationAddressClient { serialization: &self.serialization, transportation: &self.transportation }
            .remove_relation_address(id, address).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> list_projects::ListProjects::Call for Client<S, T> {
    async fn list_projects(&self) -> Result<list_projects::Response, WirespecError> {
        ListProjectsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_projects().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> create_project::CreateProject::Call for Client<S, T> {
    async fn create_project(&self, body: ProjectDraft) -> Result<create_project::Response, WirespecError> {
        CreateProjectClient { serialization: &self.serialization, transportation: &self.transportation }
            .create_project(body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> edit_project::EditProject::Call for Client<S, T> {
    async fn edit_project(&self, id: String, body: ProjectDraft) -> Result<edit_project::Response, WirespecError> {
        EditProjectClient { serialization: &self.serialization, transportation: &self.transportation }
            .edit_project(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> delete_project::DeleteProject::Call for Client<S, T> {
    async fn delete_project(&self, id: String) -> Result<delete_project::Response, WirespecError> {
        DeleteProjectClient { serialization: &self.serialization, transportation: &self.transportation }
            .delete_project(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> archive_project::ArchiveProject::Call for Client<S, T> {
    async fn archive_project(&self, id: String, body: ProjectArchived) -> Result<archive_project::Response, WirespecError> {
        ArchiveProjectClient { serialization: &self.serialization, transportation: &self.transportation }
            .archive_project(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> move_project::MoveProject::Call for Client<S, T> {
    async fn move_project(&self, id: String, body: Position) -> Result<move_project::Response, WirespecError> {
        MoveProjectClient { serialization: &self.serialization, transportation: &self.transportation }
            .move_project(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> list_tasks::ListTasks::Call for Client<S, T> {
    async fn list_tasks(&self) -> Result<list_tasks::Response, WirespecError> {
        ListTasksClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_tasks().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> list_archived_tasks::ListArchivedTasks::Call for Client<S, T> {
    async fn list_archived_tasks(&self) -> Result<list_archived_tasks::Response, WirespecError> {
        ListArchivedTasksClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_archived_tasks().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> create_task::CreateTask::Call for Client<S, T> {
    async fn create_task(&self, body: TaskDraft) -> Result<create_task::Response, WirespecError> {
        CreateTaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .create_task(body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> edit_task::EditTask::Call for Client<S, T> {
    async fn edit_task(&self, id: String, body: TaskChange) -> Result<edit_task::Response, WirespecError> {
        EditTaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .edit_task(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> dismiss_replaced::DismissReplaced::Call for Client<S, T> {
    async fn dismiss_replaced(&self, id: String) -> Result<dismiss_replaced::Response, WirespecError> {
        DismissReplacedClient { serialization: &self.serialization, transportation: &self.transportation }
            .dismiss_replaced(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> delete_task::DeleteTask::Call for Client<S, T> {
    async fn delete_task(&self, id: String) -> Result<delete_task::Response, WirespecError> {
        DeleteTaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .delete_task(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> set_task_done::SetTaskDone::Call for Client<S, T> {
    async fn set_task_done(&self, id: String, body: TaskDone) -> Result<set_task_done::Response, WirespecError> {
        SetTaskDoneClient { serialization: &self.serialization, transportation: &self.transportation }
            .set_task_done(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> move_task::MoveTask::Call for Client<S, T> {
    async fn move_task(&self, id: String, body: Position) -> Result<move_task::Response, WirespecError> {
        MoveTaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .move_task(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> assign_task::AssignTask::Call for Client<S, T> {
    async fn assign_task(&self, id: String, body: TaskProject) -> Result<assign_task::Response, WirespecError> {
        AssignTaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .assign_task(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> list_subtasks::ListSubtasks::Call for Client<S, T> {
    async fn list_subtasks(&self) -> Result<list_subtasks::Response, WirespecError> {
        ListSubtasksClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_subtasks().await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> create_subtask::CreateSubtask::Call for Client<S, T> {
    async fn create_subtask(&self, id: String, body: TaskChange) -> Result<create_subtask::Response, WirespecError> {
        CreateSubtaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .create_subtask(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> edit_subtask::EditSubtask::Call for Client<S, T> {
    async fn edit_subtask(&self, id: String, body: TaskChange) -> Result<edit_subtask::Response, WirespecError> {
        EditSubtaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .edit_subtask(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> dismiss_replaced_subtask::DismissReplacedSubtask::Call for Client<S, T> {
    async fn dismiss_replaced_subtask(&self, id: String) -> Result<dismiss_replaced_subtask::Response, WirespecError> {
        DismissReplacedSubtaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .dismiss_replaced_subtask(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> delete_subtask::DeleteSubtask::Call for Client<S, T> {
    async fn delete_subtask(&self, id: String) -> Result<delete_subtask::Response, WirespecError> {
        DeleteSubtaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .delete_subtask(id).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> set_subtask_done::SetSubtaskDone::Call for Client<S, T> {
    async fn set_subtask_done(&self, id: String, body: TaskDone) -> Result<set_subtask_done::Response, WirespecError> {
        SetSubtaskDoneClient { serialization: &self.serialization, transportation: &self.transportation }
            .set_subtask_done(id, body).await
    }
}
impl<S: Serialization + Sync, T: Transportation + Sync> move_subtask::MoveSubtask::Call for Client<S, T> {
    async fn move_subtask(&self, id: String, body: Position) -> Result<move_subtask::Response, WirespecError> {
        MoveSubtaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .move_subtask(id, body).await
    }
}
