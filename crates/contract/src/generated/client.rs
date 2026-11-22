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
pub mod list_mail_labels_client;
pub mod list_mail_client;
pub mod get_mail_client;
pub mod get_mail_assist_client;
pub mod summarize_mail_client;
pub mod check_mail_client;
pub mod revise_mail_draft_client;
pub mod save_mail_draft_client;
pub mod delete_mail_draft_client;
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
pub mod get_rounds_client;
pub mod run_round_client;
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
use super::model::model_health::ModelHealth;
use super::model::model_list::ModelList;
use super::model::model_choice::ModelChoice;
use super::model::harness_view::HarnessView;
use super::model::harness_settings::HarnessSettings;
use super::model::transcription_view::TranscriptionView;
use super::model::calendar::Calendar;
use super::model::mail_labels::MailLabels;
use super::model::mail_list::MailList;
use super::model::mail_message::MailMessage;
use super::model::mail_assist::MailAssist;
use super::model::mail_summary_text::MailSummaryText;
use super::model::mail_verdict_view::MailVerdictView;
use super::model::draft_revision_request::DraftRevisionRequest;
use super::model::draft_revision::DraftRevision;
use super::model::mail_draft_body::MailDraftBody;
use super::model::mail_draft::MailDraft;
use super::model::vault_setting::VaultSetting;
use super::model::vault_choice::VaultChoice;
use super::model::sync_view::SyncView;
use super::model::sync_settings::SyncSettings;
use super::model::sync_token::SyncToken;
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
use super::endpoint::list_mail_labels;
use list_mail_labels_client::ListMailLabelsClient;
use super::endpoint::list_mail;
use list_mail_client::ListMailClient;
use super::endpoint::get_mail;
use get_mail_client::GetMailClient;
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
use super::endpoint::get_rounds;
use get_rounds_client::GetRoundsClient;
use super::endpoint::run_round;
use run_round_client::RunRoundClient;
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
impl<S: Serialization, T: Transportation> post_messages::PostMessages::Call for Client<S, T> {
    async fn post_messages(&self, body: SendMessages) -> post_messages::Response {
        PostMessagesClient { serialization: &self.serialization, transportation: &self.transportation }
            .post_messages(body).await
    }
}
impl<S: Serialization, T: Transportation> upload_attachment::UploadAttachment::Call for Client<S, T> {
    async fn upload_attachment(&self, id: AttachmentId, attachment_name: String, body: Vec<u8>) -> upload_attachment::Response {
        UploadAttachmentClient { serialization: &self.serialization, transportation: &self.transportation }
            .upload_attachment(id, attachment_name, body).await
    }
}
impl<S: Serialization, T: Transportation> get_attachment::GetAttachment::Call for Client<S, T> {
    async fn get_attachment(&self, id: AttachmentId) -> get_attachment::Response {
        GetAttachmentClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_attachment(id).await
    }
}
impl<S: Serialization, T: Transportation> post_voice_note::PostVoiceNote::Call for Client<S, T> {
    async fn post_voice_note(&self, voice_note_id: MessageId, voice_note_authored_at: Instant, body: Vec<u8>) -> post_voice_note::Response {
        PostVoiceNoteClient { serialization: &self.serialization, transportation: &self.transportation }
            .post_voice_note(voice_note_id, voice_note_authored_at, body).await
    }
}
impl<S: Serialization, T: Transportation> post_transcription::PostTranscription::Call for Client<S, T> {
    async fn post_transcription(&self, body: Vec<u8>) -> post_transcription::Response {
        PostTranscriptionClient { serialization: &self.serialization, transportation: &self.transportation }
            .post_transcription(body).await
    }
}
impl<S: Serialization, T: Transportation> open_session::OpenSession::Call for Client<S, T> {
    async fn open_session(&self, body: OpenSessionRequest) -> open_session::Response {
        OpenSessionClient { serialization: &self.serialization, transportation: &self.transportation }
            .open_session(body).await
    }
}
impl<S: Serialization, T: Transportation> list_sessions::ListSessions::Call for Client<S, T> {
    async fn list_sessions(&self) -> list_sessions::Response {
        ListSessionsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_sessions().await
    }
}
impl<S: Serialization, T: Transportation> get_session::GetSession::Call for Client<S, T> {
    async fn get_session(&self, id: SessionId) -> get_session::Response {
        GetSessionClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_session(id).await
    }
}
impl<S: Serialization, T: Transportation> close_session::CloseSession::Call for Client<S, T> {
    async fn close_session(&self, id: SessionId) -> close_session::Response {
        CloseSessionClient { serialization: &self.serialization, transportation: &self.transportation }
            .close_session(id).await
    }
}
impl<S: Serialization, T: Transportation> remove_session_mail::RemoveSessionMail::Call for Client<S, T> {
    async fn remove_session_mail(&self, id: SessionId) -> remove_session_mail::Response {
        RemoveSessionMailClient { serialization: &self.serialization, transportation: &self.transportation }
            .remove_session_mail(id).await
    }
}
impl<S: Serialization, T: Transportation> retry_reply::RetryReply::Call for Client<S, T> {
    async fn retry_reply(&self, id: SessionId, body: RetryRequest) -> retry_reply::Response {
        RetryReplyClient { serialization: &self.serialization, transportation: &self.transportation }
            .retry_reply(id, body).await
    }
}
impl<S: Serialization, T: Transportation> get_notebook::GetNotebook::Call for Client<S, T> {
    async fn get_notebook(&self) -> get_notebook::Response {
        GetNotebookClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_notebook().await
    }
}
impl<S: Serialization, T: Transportation> get_audit::GetAudit::Call for Client<S, T> {
    async fn get_audit(&self) -> get_audit::Response {
        GetAuditClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_audit().await
    }
}
impl<S: Serialization, T: Transportation> get_assistant::GetAssistant::Call for Client<S, T> {
    async fn get_assistant(&self) -> get_assistant::Response {
        GetAssistantClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_assistant().await
    }
}
impl<S: Serialization, T: Transportation> rename_assistant::RenameAssistant::Call for Client<S, T> {
    async fn rename_assistant(&self, body: AssistantName) -> rename_assistant::Response {
        RenameAssistantClient { serialization: &self.serialization, transportation: &self.transportation }
            .rename_assistant(body).await
    }
}
impl<S: Serialization, T: Transportation> get_modes::GetModes::Call for Client<S, T> {
    async fn get_modes(&self) -> get_modes::Response {
        GetModesClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_modes().await
    }
}
impl<S: Serialization, T: Transportation> save_modes::SaveModes::Call for Client<S, T> {
    async fn save_modes(&self, body: ModeCatalog) -> save_modes::Response {
        SaveModesClient { serialization: &self.serialization, transportation: &self.transportation }
            .save_modes(body).await
    }
}
impl<S: Serialization, T: Transportation> get_model_health::GetModelHealth::Call for Client<S, T> {
    async fn get_model_health(&self) -> get_model_health::Response {
        GetModelHealthClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_model_health().await
    }
}
impl<S: Serialization, T: Transportation> list_models::ListModels::Call for Client<S, T> {
    async fn list_models(&self) -> list_models::Response {
        ListModelsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_models().await
    }
}
impl<S: Serialization, T: Transportation> switch_model::SwitchModel::Call for Client<S, T> {
    async fn switch_model(&self, body: ModelChoice) -> switch_model::Response {
        SwitchModelClient { serialization: &self.serialization, transportation: &self.transportation }
            .switch_model(body).await
    }
}
impl<S: Serialization, T: Transportation> get_harness::GetHarness::Call for Client<S, T> {
    async fn get_harness(&self) -> get_harness::Response {
        GetHarnessClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_harness().await
    }
}
impl<S: Serialization, T: Transportation> save_harness::SaveHarness::Call for Client<S, T> {
    async fn save_harness(&self, body: HarnessSettings) -> save_harness::Response {
        SaveHarnessClient { serialization: &self.serialization, transportation: &self.transportation }
            .save_harness(body).await
    }
}
impl<S: Serialization, T: Transportation> reset_harness::ResetHarness::Call for Client<S, T> {
    async fn reset_harness(&self) -> reset_harness::Response {
        ResetHarnessClient { serialization: &self.serialization, transportation: &self.transportation }
            .reset_harness().await
    }
}
impl<S: Serialization, T: Transportation> get_transcription::GetTranscription::Call for Client<S, T> {
    async fn get_transcription(&self) -> get_transcription::Response {
        GetTranscriptionClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_transcription().await
    }
}
impl<S: Serialization, T: Transportation> install_transcription::InstallTranscription::Call for Client<S, T> {
    async fn install_transcription(&self) -> install_transcription::Response {
        InstallTranscriptionClient { serialization: &self.serialization, transportation: &self.transportation }
            .install_transcription().await
    }
}
impl<S: Serialization, T: Transportation> remove_speech_model::RemoveSpeechModel::Call for Client<S, T> {
    async fn remove_speech_model(&self, name: String) -> remove_speech_model::Response {
        RemoveSpeechModelClient { serialization: &self.serialization, transportation: &self.transportation }
            .remove_speech_model(name).await
    }
}
impl<S: Serialization, T: Transportation> get_calendar::GetCalendar::Call for Client<S, T> {
    async fn get_calendar(&self, from: Option<String>, to: Option<String>) -> get_calendar::Response {
        GetCalendarClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_calendar(from, to).await
    }
}
impl<S: Serialization, T: Transportation> list_mail_labels::ListMailLabels::Call for Client<S, T> {
    async fn list_mail_labels(&self) -> list_mail_labels::Response {
        ListMailLabelsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_mail_labels().await
    }
}
impl<S: Serialization, T: Transportation> list_mail::ListMail::Call for Client<S, T> {
    async fn list_mail(&self, q: Option<String>, after: Option<String>) -> list_mail::Response {
        ListMailClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_mail(q, after).await
    }
}
impl<S: Serialization, T: Transportation> get_mail::GetMail::Call for Client<S, T> {
    async fn get_mail(&self, id: String) -> get_mail::Response {
        GetMailClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_mail(id).await
    }
}
impl<S: Serialization, T: Transportation> get_mail_assist::GetMailAssist::Call for Client<S, T> {
    async fn get_mail_assist(&self, id: String) -> get_mail_assist::Response {
        GetMailAssistClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_mail_assist(id).await
    }
}
impl<S: Serialization, T: Transportation> summarize_mail::SummarizeMail::Call for Client<S, T> {
    async fn summarize_mail(&self, id: String) -> summarize_mail::Response {
        SummarizeMailClient { serialization: &self.serialization, transportation: &self.transportation }
            .summarize_mail(id).await
    }
}
impl<S: Serialization, T: Transportation> check_mail::CheckMail::Call for Client<S, T> {
    async fn check_mail(&self, id: String) -> check_mail::Response {
        CheckMailClient { serialization: &self.serialization, transportation: &self.transportation }
            .check_mail(id).await
    }
}
impl<S: Serialization, T: Transportation> revise_mail_draft::ReviseMailDraft::Call for Client<S, T> {
    async fn revise_mail_draft(&self, id: String, body: DraftRevisionRequest) -> revise_mail_draft::Response {
        ReviseMailDraftClient { serialization: &self.serialization, transportation: &self.transportation }
            .revise_mail_draft(id, body).await
    }
}
impl<S: Serialization, T: Transportation> save_mail_draft::SaveMailDraft::Call for Client<S, T> {
    async fn save_mail_draft(&self, id: String, body: MailDraftBody) -> save_mail_draft::Response {
        SaveMailDraftClient { serialization: &self.serialization, transportation: &self.transportation }
            .save_mail_draft(id, body).await
    }
}
impl<S: Serialization, T: Transportation> delete_mail_draft::DeleteMailDraft::Call for Client<S, T> {
    async fn delete_mail_draft(&self, id: String) -> delete_mail_draft::Response {
        DeleteMailDraftClient { serialization: &self.serialization, transportation: &self.transportation }
            .delete_mail_draft(id).await
    }
}
impl<S: Serialization, T: Transportation> discuss_mail::DiscussMail::Call for Client<S, T> {
    async fn discuss_mail(&self, id: String) -> discuss_mail::Response {
        DiscussMailClient { serialization: &self.serialization, transportation: &self.transportation }
            .discuss_mail(id).await
    }
}
impl<S: Serialization, T: Transportation> get_vault::GetVault::Call for Client<S, T> {
    async fn get_vault(&self) -> get_vault::Response {
        GetVaultClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_vault().await
    }
}
impl<S: Serialization, T: Transportation> choose_vault::ChooseVault::Call for Client<S, T> {
    async fn choose_vault(&self, body: VaultChoice) -> choose_vault::Response {
        ChooseVaultClient { serialization: &self.serialization, transportation: &self.transportation }
            .choose_vault(body).await
    }
}
impl<S: Serialization, T: Transportation> forget_vault::ForgetVault::Call for Client<S, T> {
    async fn forget_vault(&self) -> forget_vault::Response {
        ForgetVaultClient { serialization: &self.serialization, transportation: &self.transportation }
            .forget_vault().await
    }
}
impl<S: Serialization, T: Transportation> get_syncs::GetSyncs::Call for Client<S, T> {
    async fn get_syncs(&self) -> get_syncs::Response {
        GetSyncsClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_syncs().await
    }
}
impl<S: Serialization, T: Transportation> connect_sync::ConnectSync::Call for Client<S, T> {
    async fn connect_sync(&self, extension: String) -> connect_sync::Response {
        ConnectSyncClient { serialization: &self.serialization, transportation: &self.transportation }
            .connect_sync(extension).await
    }
}
impl<S: Serialization, T: Transportation> disconnect_sync::DisconnectSync::Call for Client<S, T> {
    async fn disconnect_sync(&self, extension: String) -> disconnect_sync::Response {
        DisconnectSyncClient { serialization: &self.serialization, transportation: &self.transportation }
            .disconnect_sync(extension).await
    }
}
impl<S: Serialization, T: Transportation> save_sync_settings::SaveSyncSettings::Call for Client<S, T> {
    async fn save_sync_settings(&self, extension: String, body: SyncSettings) -> save_sync_settings::Response {
        SaveSyncSettingsClient { serialization: &self.serialization, transportation: &self.transportation }
            .save_sync_settings(extension, body).await
    }
}
impl<S: Serialization, T: Transportation> set_sync_token::SetSyncToken::Call for Client<S, T> {
    async fn set_sync_token(&self, extension: String, body: SyncToken) -> set_sync_token::Response {
        SetSyncTokenClient { serialization: &self.serialization, transportation: &self.transportation }
            .set_sync_token(extension, body).await
    }
}
impl<S: Serialization, T: Transportation> remove_sync_token::RemoveSyncToken::Call for Client<S, T> {
    async fn remove_sync_token(&self, extension: String) -> remove_sync_token::Response {
        RemoveSyncTokenClient { serialization: &self.serialization, transportation: &self.transportation }
            .remove_sync_token(extension).await
    }
}
impl<S: Serialization, T: Transportation> run_sync::RunSync::Call for Client<S, T> {
    async fn run_sync(&self, extension: String) -> run_sync::Response {
        RunSyncClient { serialization: &self.serialization, transportation: &self.transportation }
            .run_sync(extension).await
    }
}
impl<S: Serialization, T: Transportation> get_rounds::GetRounds::Call for Client<S, T> {
    async fn get_rounds(&self) -> get_rounds::Response {
        GetRoundsClient { serialization: &self.serialization, transportation: &self.transportation }
            .get_rounds().await
    }
}
impl<S: Serialization, T: Transportation> run_round::RunRound::Call for Client<S, T> {
    async fn run_round(&self) -> run_round::Response {
        RunRoundClient { serialization: &self.serialization, transportation: &self.transportation }
            .run_round().await
    }
}
impl<S: Serialization, T: Transportation> answer_approval::AnswerApproval::Call for Client<S, T> {
    async fn answer_approval(&self, id: ApprovalId, body: ApprovalAnswer) -> answer_approval::Response {
        AnswerApprovalClient { serialization: &self.serialization, transportation: &self.transportation }
            .answer_approval(id, body).await
    }
}
impl<S: Serialization, T: Transportation> list_pending_approvals::ListPendingApprovals::Call for Client<S, T> {
    async fn list_pending_approvals(&self) -> list_pending_approvals::Response {
        ListPendingApprovalsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_pending_approvals().await
    }
}
impl<S: Serialization, T: Transportation> list_standing_approvals::ListStandingApprovals::Call for Client<S, T> {
    async fn list_standing_approvals(&self) -> list_standing_approvals::Response {
        ListStandingApprovalsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_standing_approvals().await
    }
}
impl<S: Serialization, T: Transportation> revoke_standing_approval::RevokeStandingApproval::Call for Client<S, T> {
    async fn revoke_standing_approval(&self, id: ApprovalId) -> revoke_standing_approval::Response {
        RevokeStandingApprovalClient { serialization: &self.serialization, transportation: &self.transportation }
            .revoke_standing_approval(id).await
    }
}
impl<S: Serialization, T: Transportation> list_disclosures::ListDisclosures::Call for Client<S, T> {
    async fn list_disclosures(&self) -> list_disclosures::Response {
        ListDisclosuresClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_disclosures().await
    }
}
impl<S: Serialization, T: Transportation> erase_disclosure::EraseDisclosure::Call for Client<S, T> {
    async fn erase_disclosure(&self, id: String) -> erase_disclosure::Response {
        EraseDisclosureClient { serialization: &self.serialization, transportation: &self.transportation }
            .erase_disclosure(id).await
    }
}
impl<S: Serialization, T: Transportation> find_facts::FindFacts::Call for Client<S, T> {
    async fn find_facts(&self, body: FindFactsRequest) -> find_facts::Response {
        FindFactsClient { serialization: &self.serialization, transportation: &self.transportation }
            .find_facts(body).await
    }
}
impl<S: Serialization, T: Transportation> erase_facts::EraseFacts::Call for Client<S, T> {
    async fn erase_facts(&self, body: EraseFactsRequest) -> erase_facts::Response {
        EraseFactsClient { serialization: &self.serialization, transportation: &self.transportation }
            .erase_facts(body).await
    }
}
impl<S: Serialization, T: Transportation> erase_everything::EraseEverything::Call for Client<S, T> {
    async fn erase_everything(&self, body: EraseEverythingRequest) -> erase_everything::Response {
        EraseEverythingClient { serialization: &self.serialization, transportation: &self.transportation }
            .erase_everything(body).await
    }
}
impl<S: Serialization, T: Transportation> list_blocked_calls::ListBlockedCalls::Call for Client<S, T> {
    async fn list_blocked_calls(&self) -> list_blocked_calls::Response {
        ListBlockedCallsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_blocked_calls().await
    }
}
impl<S: Serialization, T: Transportation> erase_blocked_calls::EraseBlockedCalls::Call for Client<S, T> {
    async fn erase_blocked_calls(&self) -> erase_blocked_calls::Response {
        EraseBlockedCallsClient { serialization: &self.serialization, transportation: &self.transportation }
            .erase_blocked_calls().await
    }
}
impl<S: Serialization, T: Transportation> list_relations::ListRelations::Call for Client<S, T> {
    async fn list_relations(&self) -> list_relations::Response {
        ListRelationsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_relations().await
    }
}
impl<S: Serialization, T: Transportation> relation_facts::RelationFacts::Call for Client<S, T> {
    async fn relation_facts(&self, id: String) -> relation_facts::Response {
        RelationFactsClient { serialization: &self.serialization, transportation: &self.transportation }
            .relation_facts(id).await
    }
}
impl<S: Serialization, T: Transportation> erase_relation::EraseRelation::Call for Client<S, T> {
    async fn erase_relation(&self, id: String, body: EraseFactsRequest) -> erase_relation::Response {
        EraseRelationClient { serialization: &self.serialization, transportation: &self.transportation }
            .erase_relation(id, body).await
    }
}
impl<S: Serialization, T: Transportation> rename_relation::RenameRelation::Call for Client<S, T> {
    async fn rename_relation(&self, id: String, body: RelationName) -> rename_relation::Response {
        RenameRelationClient { serialization: &self.serialization, transportation: &self.transportation }
            .rename_relation(id, body).await
    }
}
impl<S: Serialization, T: Transportation> list_projects::ListProjects::Call for Client<S, T> {
    async fn list_projects(&self) -> list_projects::Response {
        ListProjectsClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_projects().await
    }
}
impl<S: Serialization, T: Transportation> create_project::CreateProject::Call for Client<S, T> {
    async fn create_project(&self, body: ProjectDraft) -> create_project::Response {
        CreateProjectClient { serialization: &self.serialization, transportation: &self.transportation }
            .create_project(body).await
    }
}
impl<S: Serialization, T: Transportation> edit_project::EditProject::Call for Client<S, T> {
    async fn edit_project(&self, id: String, body: ProjectDraft) -> edit_project::Response {
        EditProjectClient { serialization: &self.serialization, transportation: &self.transportation }
            .edit_project(id, body).await
    }
}
impl<S: Serialization, T: Transportation> delete_project::DeleteProject::Call for Client<S, T> {
    async fn delete_project(&self, id: String) -> delete_project::Response {
        DeleteProjectClient { serialization: &self.serialization, transportation: &self.transportation }
            .delete_project(id).await
    }
}
impl<S: Serialization, T: Transportation> archive_project::ArchiveProject::Call for Client<S, T> {
    async fn archive_project(&self, id: String, body: ProjectArchived) -> archive_project::Response {
        ArchiveProjectClient { serialization: &self.serialization, transportation: &self.transportation }
            .archive_project(id, body).await
    }
}
impl<S: Serialization, T: Transportation> move_project::MoveProject::Call for Client<S, T> {
    async fn move_project(&self, id: String, body: Position) -> move_project::Response {
        MoveProjectClient { serialization: &self.serialization, transportation: &self.transportation }
            .move_project(id, body).await
    }
}
impl<S: Serialization, T: Transportation> list_tasks::ListTasks::Call for Client<S, T> {
    async fn list_tasks(&self) -> list_tasks::Response {
        ListTasksClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_tasks().await
    }
}
impl<S: Serialization, T: Transportation> list_archived_tasks::ListArchivedTasks::Call for Client<S, T> {
    async fn list_archived_tasks(&self) -> list_archived_tasks::Response {
        ListArchivedTasksClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_archived_tasks().await
    }
}
impl<S: Serialization, T: Transportation> create_task::CreateTask::Call for Client<S, T> {
    async fn create_task(&self, body: TaskDraft) -> create_task::Response {
        CreateTaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .create_task(body).await
    }
}
impl<S: Serialization, T: Transportation> edit_task::EditTask::Call for Client<S, T> {
    async fn edit_task(&self, id: String, body: TaskChange) -> edit_task::Response {
        EditTaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .edit_task(id, body).await
    }
}
impl<S: Serialization, T: Transportation> dismiss_replaced::DismissReplaced::Call for Client<S, T> {
    async fn dismiss_replaced(&self, id: String) -> dismiss_replaced::Response {
        DismissReplacedClient { serialization: &self.serialization, transportation: &self.transportation }
            .dismiss_replaced(id).await
    }
}
impl<S: Serialization, T: Transportation> delete_task::DeleteTask::Call for Client<S, T> {
    async fn delete_task(&self, id: String) -> delete_task::Response {
        DeleteTaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .delete_task(id).await
    }
}
impl<S: Serialization, T: Transportation> set_task_done::SetTaskDone::Call for Client<S, T> {
    async fn set_task_done(&self, id: String, body: TaskDone) -> set_task_done::Response {
        SetTaskDoneClient { serialization: &self.serialization, transportation: &self.transportation }
            .set_task_done(id, body).await
    }
}
impl<S: Serialization, T: Transportation> move_task::MoveTask::Call for Client<S, T> {
    async fn move_task(&self, id: String, body: Position) -> move_task::Response {
        MoveTaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .move_task(id, body).await
    }
}
impl<S: Serialization, T: Transportation> assign_task::AssignTask::Call for Client<S, T> {
    async fn assign_task(&self, id: String, body: TaskProject) -> assign_task::Response {
        AssignTaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .assign_task(id, body).await
    }
}
impl<S: Serialization, T: Transportation> list_subtasks::ListSubtasks::Call for Client<S, T> {
    async fn list_subtasks(&self) -> list_subtasks::Response {
        ListSubtasksClient { serialization: &self.serialization, transportation: &self.transportation }
            .list_subtasks().await
    }
}
impl<S: Serialization, T: Transportation> create_subtask::CreateSubtask::Call for Client<S, T> {
    async fn create_subtask(&self, id: String, body: TaskChange) -> create_subtask::Response {
        CreateSubtaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .create_subtask(id, body).await
    }
}
impl<S: Serialization, T: Transportation> edit_subtask::EditSubtask::Call for Client<S, T> {
    async fn edit_subtask(&self, id: String, body: TaskChange) -> edit_subtask::Response {
        EditSubtaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .edit_subtask(id, body).await
    }
}
impl<S: Serialization, T: Transportation> dismiss_replaced_subtask::DismissReplacedSubtask::Call for Client<S, T> {
    async fn dismiss_replaced_subtask(&self, id: String) -> dismiss_replaced_subtask::Response {
        DismissReplacedSubtaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .dismiss_replaced_subtask(id).await
    }
}
impl<S: Serialization, T: Transportation> delete_subtask::DeleteSubtask::Call for Client<S, T> {
    async fn delete_subtask(&self, id: String) -> delete_subtask::Response {
        DeleteSubtaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .delete_subtask(id).await
    }
}
impl<S: Serialization, T: Transportation> set_subtask_done::SetSubtaskDone::Call for Client<S, T> {
    async fn set_subtask_done(&self, id: String, body: TaskDone) -> set_subtask_done::Response {
        SetSubtaskDoneClient { serialization: &self.serialization, transportation: &self.transportation }
            .set_subtask_done(id, body).await
    }
}
impl<S: Serialization, T: Transportation> move_subtask::MoveSubtask::Call for Client<S, T> {
    async fn move_subtask(&self, id: String, body: Position) -> move_subtask::Response {
        MoveSubtaskClient { serialization: &self.serialization, transportation: &self.transportation }
            .move_subtask(id, body).await
    }
}
