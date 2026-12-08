use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::mail::{AppliedAct, InboxRowClosed, InboxRowState, ProposedAct, task_title};
use pa_domain::model::TaskId;

use crate::port::inbound::{
    ApplyOutcome, MailRunActs, ProposedTask, TaskCreation, TaskError, Tasks, UndoOutcome,
};
use crate::port::outbound::{Clock, MailInboxRunStore, StoreError};
use crate::service::kind;

/// Apply and Undo all of the Mail Inbox Run Report (ADR 0076). A Task is local and the user pressed the button, so it
/// asks no Approval. Archive is not here: it is the button act of `MailActService`, with its own Approval.
pub struct MailRunActService {
    tasks: Arc<dyn Tasks>,
    store: Arc<dyn MailInboxRunStore>,
    clock: Arc<dyn Clock>,
    /// One Apply or Undo all at a time: the check that the row has no Tasks and the making of them are one step, so
    /// two windows pressing Apply together do not make every Task twice.
    busy: tokio::sync::Mutex<()>,
}

impl MailRunActService {
    pub fn new(tasks: Arc<dyn Tasks>, store: Arc<dyn MailInboxRunStore>, clock: Arc<dyn Clock>) -> Self {
        Self { tasks, store, clock, busy: tokio::sync::Mutex::new(()) }
    }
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
        {
            return Ok(ApplyOutcome::Refused);
        }
        let mut drafts = Vec::new();
        for task in tasks {
            match (task.act, task_title(&task.title)) {
                (ProposedAct::Task | ProposedAct::WaitingFor, Some(title)) => drafts.push((task, title)),
                _ => return Ok(ApplyOutcome::Blank),
            }
        }
        if drafts.is_empty() {
            return Ok(ApplyOutcome::Blank);
        }
        let mut made = Vec::new();
        for (task, title) in drafts {
            // The link back is the only text of the description: nothing from the mail goes into it.
            let created = self.tasks.create_task(None, &title, &format!("#/mail/{mail_id}"), task.due).await;
            let made_task = match created {
                Ok(TaskCreation::Created(made)) => made,
                Ok(_) => {
                    self.rollback(mail_id, &made).await;
                    return Ok(ApplyOutcome::Blank);
                }
                Err(error) => {
                    self.rollback(mail_id, &made).await;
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
                self.rollback(mail_id, &made).await;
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
        for act in acts {
            // A Task the user changed after Apply is removed as well; one the user deleted is gone already.
            match self.tasks.delete_task(act.task_id).await {
                Ok(_) => {}
                Err(TaskError::Store(error)) => return Err(error),
                Err(TaskError::Archived) => return Ok(UndoOutcome::ProjectArchived),
                Err(_) => return Ok(UndoOutcome::Failed),
            }
            self.store.remove_act(mail_id, act.task_id)?;
        }
        // An archived row is opened again by the Undo of the archive (`MailActService`), not here.
        if row.closed_as == Some(InboxRowClosed::Applied) {
            self.store.close(mail_id, None, self.clock.now())?;
        }
        Ok(UndoOutcome::Undone)
    }
}

impl MailRunActService {
    /// Removes the Tasks a failed Apply made and their records, so the row stays open and the user can try again.
    async fn rollback(&self, mail_id: &str, made: &[TaskId]) {
        for id in made {
            // The record stays when the Task could not be removed: Undo all can still reach it.
            if self.tasks.delete_task(*id).await.is_ok() {
                let _ = self.store.remove_act(mail_id, *id);
            }
        }
    }
}
