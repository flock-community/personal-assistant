use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::audit::{AuditPage, AuditRecords, audit_export};
use pa_domain::connector::Link;
use pa_domain::context::{check_in_message, opening_message};
use pa_domain::model::{
    AssistantMessage, AttachmentId, ClientGroupRef, ConnectorExchange, Fact, Message, MessageId, Session,
    SessionId, Thread, ThreadId, UserMessage,
};

use super::mail_assist::is_discussed_mail;
use super::{AssistantService, ConsolidationService, ModeService, NotebookService, Ports, ReplyService};
use crate::port::inbound::{
    Consolidation, RetryOutcome, SendMessages, SendOutcome, SessionListItem, SessionMail, SessionView,
    Sessions,
};
use crate::port::outbound::{StoreError, in_transaction};
use crate::settings::LiveSettings;

pub struct SessionService {
    ports: Ports,
    replies: Arc<ReplyService>,
    consolidation: ConsolidationService,
    notebook: Arc<NotebookService>,
    assistant: Arc<AssistantService>,
    modes: Arc<ModeService>,
    settings: LiveSettings,
}

impl SessionService {
    pub fn new(
        ports: Ports,
        replies: Arc<ReplyService>,
        consolidation: ConsolidationService,
        notebook: Arc<NotebookService>,
        assistant: Arc<AssistantService>,
        modes: Arc<ModeService>,
        settings: LiveSettings,
    ) -> Self {
        Self { ports, replies, consolidation, notebook, assistant, modes, settings }
    }

    /// Each Message with the uploads `attached` names for it (ADR 0059), or why they cannot be sent with it.
    fn with_attachments(
        &self,
        messages: Vec<UserMessage>,
        attached: &HashMap<MessageId, Vec<AttachmentId>>,
    ) -> Result<Result<Vec<UserMessage>, String>, StoreError> {
        let max = self.settings.get().attachments.max_per_message as usize;
        let mut resolved = Vec::new();
        let mut named = HashSet::new();
        for message in messages {
            let ids = attached.get(&message.id).map(Vec::as_slice).unwrap_or_default();
            if ids.len() > max {
                return Ok(Err(format!("Message {} has more than {max} attachments", message.id)));
            }
            let mut attachments = Vec::new();
            for id in ids {
                if !named.insert(*id) {
                    return Ok(Err(format!("Attachment {id} is named twice")));
                }
                let Some(attachment) = self.ports.attachments.find(*id)? else {
                    return Ok(Err(format!("No upload with id {id}")));
                };
                if self.ports.attachments.message_of(*id)?.is_some_and(|sent_with| sent_with != message.id) {
                    return Ok(Err(format!("Attachment {id} was sent with another Message")));
                }
                attachments.push(attachment);
            }
            resolved.push(UserMessage { attachments, ..message });
        }
        Ok(Ok(resolved))
    }

    /// The Session minted for this client group ref, if one was.
    pub fn find_by_group_ref(&self, reference: &ClientGroupRef) -> Result<Option<Session>, StoreError> {
        self.ports.sessions.find_by_group_ref(reference)
    }

    fn view(&self, session: Session) -> Result<SessionView, StoreError> {
        let thread = match session.thread_id {
            Some(id) => self.ports.threads.find(id)?.map(|t| t.name),
            None => None,
        };
        let mut recalled = HashMap::new();
        for message in &session.messages {
            if let Message::Assistant(reply) = message {
                for id in &reply.recalled {
                    if !recalled.contains_key(id)
                        && let Some(fact) = self.ports.facts.find_by_id(*id)?
                    {
                        recalled.insert(*id, fact);
                    }
                }
            }
        }
        let mut disclosures: HashMap<MessageId, Vec<_>> = HashMap::new();
        let replies: Vec<MessageId> = session.messages.iter().map(Message::id).collect();
        for disclosure in self.ports.disclosures.all()?.into_iter().rev() {
            if let (Some(session_id), Some(reply_id)) = (&disclosure.session_id, disclosure.reply_id)
                && *session_id == session.id
                && replies.contains(&reply_id)
            {
                disclosures.entry(reply_id).or_default().push(disclosure);
            }
        }
        let mail = self.attached_mail(&session)?.map(|exchange| SessionMail {
            mail_id: serde_json::from_str::<serde_json::Value>(&exchange.exchange.call.arguments)
                .ok()
                .and_then(|arguments| arguments.get("id")?.as_str().map(str::to_string)),
        });
        let mut links: HashMap<MessageId, Vec<Link>> = HashMap::new();
        for (reply, exchanges) in self.ports.sessions.exchanges(&session.id)? {
            let of_reply = links.entry(reply).or_default();
            for link in exchanges.into_iter().flat_map(|e| e.exchange.links) {
                // A Task renamed later in the reply shows its last title.
                match of_reply.iter_mut().find(|l| (l.kind, &l.id) == (link.kind, &link.id)) {
                    Some(seen) => seen.title = link.title,
                    None => of_reply.push(link),
                }
            }
        }
        Ok(SessionView { session, thread, recalled, disclosures, mail, links })
    }

    /// The exchange on the opening Message of a Session the user opened with Discuss in chat (ADR 0058). A reply to
    /// the user always follows a Message of the user, so only an attached mail hangs on the first Message. A Scheduled
    /// Task's run also stores what it read there (ADR 0080), as a search, which is no attached mail.
    fn attached_mail(&self, session: &Session) -> Result<Option<ConnectorExchange>, StoreError> {
        let Some(Message::Assistant(opening)) = session.messages.first() else { return Ok(None) };
        Ok(self
            .ports
            .sessions
            .exchanges(&session.id)?
            .remove(&opening.id)
            .and_then(|e| e.into_iter().find(|e| is_discussed_mail(&e.exchange.call.name))))
    }

    fn found(&self, id: &SessionId) -> Result<Session, StoreError> {
        self.ports
            .sessions
            .find(id)?
            .ok_or_else(|| StoreError(format!("session {id} vanished after a write")))
    }

    fn stored_facts(&self, sessions: &[Session]) -> Result<Vec<Fact>, StoreError> {
        let ids: Vec<MessageId> = sessions.iter().flat_map(|s| s.messages.iter().map(Message::id)).collect();
        self.ports.facts.find_by_messages(&ids)
    }

    fn threads_by_id(&self) -> Result<HashMap<ThreadId, Thread>, StoreError> {
        Ok(self.ports.threads.all()?.into_iter().map(|t| (t.id, t)).collect())
    }
}

#[async_trait]
impl Sessions for SessionService {
    async fn open(&self, onboarding: bool) -> Result<SessionView, StoreError> {
        let now = self.ports.clock.now();
        let id = self.ports.sessions.open(&Session::new(SessionId::mint(), now, None))?;
        let opening = if onboarding {
            Some(opening_message(&self.assistant.current()?))
        } else if self.replies.todays_focus()?.is_none() {
            Some(check_in_message().to_string())
        } else {
            None
        };
        if let Some(text) = opening {
            let opening = AssistantMessage {
                id: MessageId::mint(),
                authored_at: now,
                text,
                answers: Vec::new(),
                recalled: Vec::new(),
            };
            self.ports.sessions.append(&id, &[Message::Assistant(opening)])?;
        }
        tracing::debug!(session = %id, onboarding, "opened session");
        self.view(self.found(&id)?)
    }

    async fn send(&self, command: SendMessages) -> Result<SendOutcome, StoreError> {
        let sessions = &self.ports.sessions;
        // Before a Session is opened for the batch, so a refused batch stores nothing.
        let resolved = match self.with_attachments(command.messages.clone(), &command.attached)? {
            Ok(resolved) => resolved,
            Err(reason) => return Ok(SendOutcome::InvalidAttachments(reason)),
        };
        let session_id = match command.session_id {
            Some(id) => {
                if sessions.find(&id)?.is_none() {
                    return Ok(SendOutcome::UnknownSession(id));
                }
                id
            }
            None => {
                // A Session minted for a batch opens no later than its earliest Message (ADR 0011).
                let opened_at = command
                    .messages
                    .iter()
                    .map(|m| m.authored_at)
                    .chain([self.ports.clock.now()])
                    .min()
                    .expect("the clock gives one instant");
                sessions.open(&Session::new(
                    SessionId::mint(),
                    opened_at,
                    command.client_group_ref.clone(),
                ))?
            }
        };
        if sessions.find(&session_id)?.is_some_and(|s| s.is_closed()) {
            return Ok(SendOutcome::ClosedSession(session_id));
        }
        // A Message in a Mode the catalog does not know, or in none, is stored in the default (ADR 0043).
        let catalog = self.modes.current()?;
        let messages: Vec<Message> = resolved
            .into_iter()
            .map(|message| Message::User(UserMessage { mode: catalog.received(&message.mode), ..message }))
            .collect();
        let new: Vec<_> = in_transaction(self.ports.transactions.as_ref(), || {
            let appended = sessions.append(&session_id, &messages)?;
            for message in messages.iter().filter_map(Message::as_user) {
                let ids: Vec<AttachmentId> = message.attachments.iter().map(|a| a.id).collect();
                if !ids.is_empty() {
                    self.ports.attachments.attach(message.id, &ids)?;
                }
            }
            Ok(appended)
        })?
        .into_iter()
        .filter_map(|m| m.as_user().cloned())
        .collect();
        tracing::debug!(session = %session_id, messages = command.messages.len(), new = new.len(), "received batch");
        if !new.is_empty() {
            self.replies.reply_to(&session_id, new);
        }
        Ok(SendOutcome::Accepted { session_id, accepted: command.messages.iter().map(|m| m.id).collect() })
    }

    async fn retry(&self, id: &SessionId, answers: &[MessageId]) -> Result<RetryOutcome, StoreError> {
        let Some(session) = self.ports.sessions.find(id)? else { return Ok(RetryOutcome::UnknownSession) };
        if session.is_closed() {
            return Ok(RetryOutcome::ClosedSession);
        }
        let mut settled: HashSet<MessageId> = session
            .messages
            .iter()
            .filter_map(|m| match m {
                Message::Assistant(reply) => Some(reply.answers.clone()),
                _ => None,
            })
            .flatten()
            .collect();
        settled.extend(
            self.ports
                .approvals
                .pending()?
                .into_iter()
                .filter(|a| &a.session_id == id)
                .flat_map(|a| a.answers),
        );
        let batch: Vec<_> = session
            .user_messages()
            .filter(|m| answers.contains(&m.id) && !settled.contains(&m.id))
            .cloned()
            .collect();
        if batch.is_empty() {
            return Ok(RetryOutcome::NothingToRetry);
        }
        let queued = batch.iter().map(|m| m.id).collect();
        tracing::debug!(session = %id, messages = batch.len(), "retrying a reply");
        self.replies.reply_to(id, batch);
        Ok(RetryOutcome::Queued(queued))
    }

    fn lost(&self, id: &SessionId) -> Result<Vec<MessageId>, StoreError> {
        self.replies.lost(id)
    }

    fn cancel(&self, id: &SessionId) {
        self.replies.cancel(id);
    }

    async fn get(&self, id: &SessionId) -> Result<Option<SessionView>, StoreError> {
        self.ports.sessions.find(id)?.map(|session| self.view(session)).transpose()
    }

    async fn list(&self) -> Result<Vec<SessionListItem>, StoreError> {
        let threads = self.threads_by_id()?;
        Ok(self
            .ports
            .sessions
            .listed()?
            .into_iter()
            .map(|listed| SessionListItem {
                thread: listed.thread_id.and_then(|id| threads.get(&id)).map(|t| t.name.clone()),
                id: listed.id,
                opened_at: listed.opened_at,
                closed_at: listed.closed_at,
                title: listed.title,
                last_activity_at: listed.last_activity_at,
            })
            .collect())
    }

    async fn close(&self, id: &SessionId) -> Result<Option<SessionView>, StoreError> {
        let was_open = self.ports.sessions.find(id)?.is_some_and(|s| !s.is_closed());
        let now = self.ports.clock.now();
        let Some(closed) = self.ports.sessions.update(id, &mut |session| {
            session.closed_at.get_or_insert(now);
        })?
        else {
            return Ok(None);
        };
        self.ports.approvals.end_session_approvals(id)?;
        if was_open {
            self.consolidation.consolidate(&closed).await?;
            self.notebook.update_in_background();
        }
        self.view(closed).map(Some)
    }

    async fn remove_mail(&self, id: &SessionId) -> Result<Option<SessionView>, StoreError> {
        let Some(session) = self.ports.sessions.find(id)? else { return Ok(None) };
        let Some(attached) = self.attached_mail(&session)? else { return Ok(None) };
        let call = &attached.exchange.call;
        self.ports.sessions.erase_exchange_content(session.messages[0].id(), &call.name, &call.arguments)?;
        tracing::debug!(session = %id, "removed the mail from a session");
        self.view(self.found(id)?).map(Some)
    }

    async fn audit(&self) -> Result<Vec<AuditPage>, StoreError> {
        let all = self.ports.sessions.all()?;
        let facts = self.stored_facts(&all)?;
        let threads = self.threads_by_id()?;
        let mut summaries = HashMap::new();
        for id in threads.keys() {
            if let Some(summary) = self.ports.summaries.find(*id)? {
                summaries.insert(*id, summary);
            }
        }
        let mut states = HashMap::new();
        for session in &all {
            if let Some(state) = self.ports.session_states.find(&session.id)? {
                states.insert(session.id.clone(), state);
            }
        }
        let mut exchanges = HashMap::new();
        for session in &all {
            exchanges.extend(self.ports.sessions.exchanges(&session.id)?);
        }
        let disclosures = self.ports.disclosures.all()?;
        let delegations = self.ports.delegations.delegations()?;
        let mut steps = HashMap::new();
        for delegation in &delegations {
            steps.insert(delegation.id, self.ports.delegations.steps(delegation.id)?);
        }
        let pages = audit_export(&AuditRecords {
            sessions: &all,
            facts: &facts,
            threads: &threads,
            summaries: &summaries,
            session_states: &states,
            disclosures: &disclosures,
            exchanges: &exchanges,
            relations: &self.ports.relations.all()?.into_iter().map(|r| (r.id, r)).collect(),
            addresses: &self.ports.relations.addresses()?,
            mail_assist: &self.ports.mail_assist.all()?,
            mail_runs: &self.ports.mail_assist.run_log()?,
            mail_failures: &self.ports.mail_assist.failures()?,
            inbox_runs: &self.ports.mail_inbox_runs.runs()?,
            inbox_mails: &self.ports.mail_inbox_runs.mails()?,
            briefs: &self.ports.briefs.briefs()?,
            tasks: &self.ports.rounds.scheduled_tasks()?,
            task_runs: &self.ports.rounds.task_runs()?,
            delegations: &delegations,
            delegation_steps: &steps,
            matters: &self.ports.matters.matters()?,
            place: &self.replies.place(),
        });
        tracing::debug!(
            pages = pages.len(),
            sessions = all.len(),
            facts = facts.len(),
            "rendered audit export"
        );
        Ok(pages)
    }
}
