use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::mail::{AppliedAct, AppliedDraft, InboxRowClosed, InboxRowState, ProposedAct, task_title};
use pa_domain::model::TaskId;

use crate::port::inbound::{
    ApplyOutcome, MailAssist, MailAssistError, MailRunActs, ProposedTask, TaskCreation, TaskError, Tasks,
    UndoOutcome,
};
use crate::port::outbound::{Clock, MailInboxRunStore, StoreError};
use crate::service::kind;

/// Apply and Undo all of the Mail Inbox Run Report (ADR 0076). A Task is local and the user pressed the button, so it
/// asks no Approval. Archive is not here: it is the button act of `MailActService`, with its own Approval. A Reply
/// Proposal becomes the local draft of the mail (ADR 0083); nothing is sent.
pub struct MailRunActService {
    tasks: Arc<dyn Tasks>,
    assist: Arc<dyn MailAssist>,
    store: Arc<dyn MailInboxRunStore>,
    clock: Arc<dyn Clock>,
    /// One Apply or Undo all at a time: the check that the row has no Tasks and the making of them are one step, so
    /// two windows pressing Apply together do not make every Task twice.
    busy: tokio::sync::Mutex<()>,
}

impl MailRunActService {
    pub fn new(
        tasks: Arc<dyn Tasks>,
        assist: Arc<dyn MailAssist>,
        store: Arc<dyn MailInboxRunStore>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self { tasks, assist, store, clock, busy: tokio::sync::Mutex::new(()) }
    }
}

/// Whether anything an Apply or an Inform made for the mail is still there: its Tasks, the draft of a Reply or its
/// Inform. The row of such a mail stays applied.
pub(crate) fn still_applied(store: &dyn MailInboxRunStore, mail_id: &str) -> Result<bool, StoreError> {
    Ok(store.acts()?.iter().any(|a| a.mail_id == mail_id)
        || store.drafts()?.iter().any(|d| d.mail_id == mail_id)
        || store.informs()?.iter().any(|i| i.mail_id == mail_id))
}

#[async_trait]
impl MailRunActs for MailRunActService {
    async fn apply(&self, mail_id: &str, tasks: &[ProposedTask]) -> Result<ApplyOutcome, StoreError> {
        let _one_at_a_time = self.busy.lock().await;
        let Some(row) = self.store.mails()?.into_iter().find(|m| m.mail_id == mail_id) else {
            return Ok(ApplyOutcome::NotInRun);
        };
        // A mail that instructs the assistant gets no Proposal, so nothing is made from it. A second Apply would make
        // the Tasks twice: Undo all comes first.
        if row.state != InboxRowState::Proposed
            || row.closed_as.is_some_and(|c| c != InboxRowClosed::Applied && c != InboxRowClosed::Archived)
            || self.store.acts()?.iter().any(|a| a.mail_id == mail_id)
            || self.store.drafts()?.iter().any(|d| d.mail_id == mail_id)
        {
            return Ok(ApplyOutcome::Refused);
        }
        let mut drafts = Vec::new();
        let mut reply = false;
        for task in tasks {
            match (task.act, task_title(&task.title)) {
                (ProposedAct::Task | ProposedAct::WaitingFor, Some(title)) => drafts.push((task, title)),
                (ProposedAct::Reply, _) => reply = true,
                _ => return Ok(ApplyOutcome::Blank),
            }
        }
        if drafts.is_empty() && !reply {
            return Ok(ApplyOutcome::Blank);
        }
        // The text is the one the run wrote and stored with the Proposal; a request carries none. A Proposal that was
        // swept since the report was read is a row that changed, as for a closed row.
        let mut draft_made: Option<String> = None;
        if reply {
            let stored = self.assist.stored(mail_id).await.map_err(store_error)?;
            let Some(text) = stored.proposal.filter(|p| p.act == ProposedAct::Reply).and_then(|p| p.draft)
            else {
                return Ok(ApplyOutcome::Refused);
            };
            // The draft comes first: at the cap nothing at all is made (ADR 0083). A draft the mail has already is
            // kept, also one the user saved a moment ago.
            let created = match self.assist.create_draft(mail_id, &text).await {
                Ok(Some(_)) => true,
                Ok(None) => return Ok(ApplyOutcome::Refused),
                Err(MailAssistError::DraftExists) => false,
                Err(MailAssistError::DraftsFull) => return Ok(ApplyOutcome::DraftsFull),
                Err(MailAssistError::Store(error)) => return Err(error),
                Err(_) => return Ok(ApplyOutcome::Failed),
            };
            let recorded = AppliedDraft {
                mail_id: mail_id.to_string(),
                body: text,
                created,
                applied_at: self.clock.now(),
            };
            if let Err(error) = self.store.add_draft(&recorded) {
                self.rollback(mail_id, &[], created.then_some(&recorded.body)).await;
                return Err(error);
            }
            draft_made = created.then_some(recorded.body);
        }
        let mut made = Vec::new();
        for (task, title) in drafts {
            // The link back is the only text of the description: nothing from the mail goes into it.
            let created = self.tasks.create_task(None, &title, &format!("#/mail/{mail_id}"), task.due).await;
            let made_task = match created {
                Ok(TaskCreation::Created(made)) => made,
                Ok(_) => {
                    self.rollback(mail_id, &made, draft_made.as_deref()).await;
                    return Ok(ApplyOutcome::Blank);
                }
                Err(error) => {
                    self.rollback(mail_id, &made, draft_made.as_deref()).await;
                    return match error {
                        TaskError::Store(error) => Err(error),
                        error => {
                            tracing::warn!(
                                error = kind(&error),
                                "a Task of the mail inbox run could not be made"
                            );
                            Ok(ApplyOutcome::Failed)
                        }
                    };
                }
            };
            let act = AppliedAct {
                mail_id: mail_id.to_string(),
                act: task.act,
                task_id: made_task.id,
                applied_at: self.clock.now(),
            };
            if let Err(error) = self.store.add_act(&act) {
                // Without its record Undo all could not remove the Task.
                let _ = self.tasks.delete_task(made_task.id).await;
                self.rollback(mail_id, &made, draft_made.as_deref()).await;
                return Err(error);
            }
            made.push(made_task.id);
        }
        // An archived row stays archived: the Approval of that act was answered already.
        if row.closed_as.is_none() {
            self.store.close(mail_id, Some(InboxRowClosed::Applied), self.clock.now())?;
        }
        Ok(ApplyOutcome::Applied)
    }

    async fn undo(&self, mail_id: &str) -> Result<UndoOutcome, StoreError> {
        let _one_at_a_time = self.busy.lock().await;
        let Some(row) = self.store.mails()?.into_iter().find(|m| m.mail_id == mail_id) else {
            return Ok(UndoOutcome::NotInRun);
        };
        let acts: Vec<AppliedAct> = self.store.acts()?.into_iter().filter(|a| a.mail_id == mail_id).collect();
        // A Task of the list that is linked, or whose create waits, is the user's at the Connector: a delete here would
        // be sent there. Only a Task in the list can be one: a deleted or archived one is not in it.
        let linked: Vec<_> = self
            .tasks
            .all_tasks()
            .await?
            .into_iter()
            .filter(|t| t.link.is_some() || t.unsent.is_some())
            .map(|t| t.id)
            .collect();
        let mut left = false;
        for act in acts {
            if linked.contains(&act.task_id) {
                left = true;
                continue;
            }
            // A Task the user changed after Apply is removed as well; one the user deleted is gone already.
            match self.tasks.delete_task(act.task_id).await {
                Ok(_) => {}
                Err(TaskError::Store(error)) => return Err(error),
                Err(TaskError::Archived) => return Ok(UndoOutcome::ProjectArchived),
                Err(_) => return Ok(UndoOutcome::Failed),
            }
            self.store.remove_act(mail_id, act.task_id)?;
        }
        // A draft the user changed since is theirs; one the mail had before Apply was never ours.
        if let Some(draft) = self.store.drafts()?.into_iter().find(|d| d.mail_id == mail_id) {
            if draft.created {
                self.assist.delete_draft_if(mail_id, &draft.body).await?;
            }
            self.store.remove_draft(mail_id)?;
        }
        if left {
            return Ok(UndoOutcome::Linked);
        }
        // An archived row is opened again by the Undo of the archive (`MailActService`), not here.
        if row.closed_as == Some(InboxRowClosed::Applied) && !still_applied(self.store.as_ref(), mail_id)? {
            self.store.close(mail_id, None, self.clock.now())?;
        }
        Ok(UndoOutcome::Undone)
    }
}

impl MailRunActService {
    /// Removes what a failed Apply made, so the row stays open and the user can try again: the Tasks and their records,
    /// and the record of the draft with the draft itself when Apply created it (`draft_made` is its text).
    async fn rollback(&self, mail_id: &str, made: &[TaskId], draft_made: Option<&str>) {
        for id in made {
            // The record stays when the Task could not be removed: Undo all can still reach it.
            if self.tasks.delete_task(*id).await.is_ok() {
                let _ = self.store.remove_act(mail_id, *id);
            }
        }
        // A draft the user saved since is theirs, as for Undo all.
        if let Some(text) = draft_made {
            let _ = self.assist.delete_draft_if(mail_id, text).await;
        }
        let _ = self.store.remove_draft(mail_id);
    }
}

/// `MailAssist::stored` reads the database only; any other error is reported as a store failure.
fn store_error(error: MailAssistError) -> StoreError {
    match error {
        MailAssistError::Store(error) => error,
        other => StoreError(other.to_string()),
    }
}
