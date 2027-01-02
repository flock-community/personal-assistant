//! The Audit Export: every Session, Thread and Subject as linked Markdown pages, rendered by templates on read. It
//! hides nothing, so inferred and superseded Facts and the Thread summaries render, and so does what the assistant
//! works out from them on read: the focus of each day and the whole session state. The first page is the index.

use std::collections::HashMap;
use std::fmt::Write;
use std::sync::LazyLock;

use regex::Regex;

use crate::connector::Disclosure;
use crate::context::{DayFocus, Place, SessionState, focus_by_day};
use crate::delegation::{Delegation, Step};
use crate::format::{day, minute};
use crate::mail::{InboxRun, InboxRunMail, MailAssistEntry, MailAssistFailure, MailAssistRun};
use crate::matter::Matter;
use crate::model::{
    ConnectorExchange, DelegationId, Fact, FactId, Message, MessageId, ModelPart, Provenance, Relation,
    RelationId, Session, SessionId, Subject, Thread, ThreadId, ThreadSummary,
};
use crate::round::{RoundBrief, ScheduledTask, TaskRun};

const NO_THREAD: &str = "No thread";
const DISCLOSURES: &str = "Disclosures";
const MAIL_ASSIST: &str = "Mail assist";
const INBOX_RUNS: &str = "Mail inbox runs";
const DEVELOPMENTS: &str = "Latest developments";
const TASKS: &str = "Scheduled tasks";
const DELEGATIONS: &str = "Delegations";
const MATTERS: &str = "Decisions";
const FOCUS: &str = "Focus by day";

/// One page of the Audit Export. Other pages link to it as `[[title]]`; `path` places it in an Obsidian vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditPage {
    pub path: String,
    pub title: String,
    pub markdown: String,
}

#[derive(Clone, Copy, Debug)]
pub struct AuditRecords<'a> {
    pub sessions: &'a [Session],
    pub facts: &'a [Fact],
    pub threads: &'a HashMap<ThreadId, Thread>,
    pub summaries: &'a HashMap<ThreadId, ThreadSummary>,
    pub session_states: &'a HashMap<SessionId, SessionState>,
    pub disclosures: &'a [Disclosure],
    /// The Connector exchanges by the reply they led to.
    pub exchanges: &'a HashMap<MessageId, Vec<ConnectorExchange>>,
    pub relations: &'a HashMap<RelationId, Relation>,
    /// The mail addresses the user gave the Relations (ADR 0072), each with its Relation.
    pub addresses: &'a [(String, RelationId)],
    /// What the assistant stored about the user's mail (ADR 0038).
    pub mail_assist: &'a [MailAssistEntry],
    /// The kept runs of the sweeper and the prefetch, oldest first. The page keeps this order for runs that started
    /// at the same time, so give them in the order they were written.
    pub mail_runs: &'a [MailAssistRun],
    /// The failed tries of summaries and verdicts (PER-151): counts and cause codes only.
    pub mail_failures: &'a [MailAssistFailure],
    /// The Mail Inbox Runs (ADR 0074), oldest first, and the mails they took by run and position.
    pub inbox_runs: &'a [InboxRun],
    pub inbox_mails: &'a [InboxRunMail],
    /// The Latest developments that Rounds wrote and that are still kept (ADR 0040).
    pub briefs: &'a [RoundBrief],
    /// The Scheduled Tasks the user wrote and their kept runs (ADR 0080).
    pub tasks: &'a [ScheduledTask],
    pub task_runs: &'a [TaskRun],
    /// The work handed to external agents (ADR 0103).
    pub delegations: &'a [Delegation],
    /// What the agents said and did in them.
    pub delegation_steps: &'a HashMap<DelegationId, Vec<Step>>,
    /// The Matters that are kept, open and closed, oldest first (ADR 0102).
    pub matters: &'a [Matter],
    /// Where the user is: a day's focus is the check-in of that day in the user's zone.
    pub place: &'a Place,
}

pub fn audit_export(records: &AuditRecords<'_>) -> Vec<AuditPage> {
    let pages = Pages::new(records);
    let mut result = vec![pages.index()];
    result.extend(pages.sessions.iter().map(|session| pages.session_page(session)));
    result.extend(pages.threads.iter().map(|thread| pages.thread_page(thread)));
    result.extend(pages.subjects.iter().map(|subject| pages.subject_page(*subject)));
    result.extend(pages.focus_page());
    result.extend(pages.disclosures_page());
    result.extend(pages.mail_assist_page());
    result.extend(pages.inbox_runs_page());
    result.extend(pages.developments_page());
    result.extend(pages.tasks_page(records));
    result.extend(delegations_page(records.delegations, records.delegation_steps));
    result.extend(matters_page(records.matters));
    result
}

fn delegations_page(
    delegations: &[Delegation],
    steps: &HashMap<DelegationId, Vec<Step>>,
) -> Option<AuditPage> {
    if delegations.is_empty() {
        return None;
    }
    let blocks: Vec<String> = delegations
        .iter()
        .map(|d| {
            let mut block = format!(
                "## {} · {}\n\n{} in {}\n\n{}\n",
                minute(d.created_at),
                d.state.name(),
                d.agent_name(),
                d.folder.as_deref().unwrap_or("no folder yet"),
                quote(&d.brief)
            );
            for text in [&d.changes, &d.result].into_iter().flatten() {
                let _ = write!(block, "\n{}\n", quote(text));
            }
            for (at, step) in steps.get(&d.id).into_iter().flatten().enumerate() {
                let gap = if at == 0 { "\nSteps:\n\n" } else { "" };
                let _ = writeln!(
                    block,
                    "{gap}- {} {}: {}",
                    minute(step.at),
                    step.kind.name(),
                    step.text.replace('\n', " ")
                );
            }
            block
        })
        .collect();
    Some(page(DELEGATIONS.into(), format!("{DELEGATIONS}.md"), blocks.join("\n")))
}

struct Pages<'a> {
    sessions: Vec<&'a Session>,
    facts: Vec<&'a Fact>,
    threads: Vec<&'a Thread>,
    subjects: Vec<Subject>,
    thread_by_id: &'a HashMap<ThreadId, Thread>,
    summaries: &'a HashMap<ThreadId, ThreadSummary>,
    session_states: &'a HashMap<SessionId, SessionState>,
    disclosures: Vec<&'a Disclosure>,
    focus: Vec<DayFocus<'a>>,
    exchanges: &'a HashMap<MessageId, Vec<ConnectorExchange>>,
    relations: &'a HashMap<RelationId, Relation>,
    addresses: &'a [(String, RelationId)],
    mail_assist: Vec<&'a MailAssistEntry>,
    mail_runs: Vec<&'a MailAssistRun>,
    mail_failures: Vec<&'a MailAssistFailure>,
    inbox_runs: &'a [InboxRun],
    inbox_mails: &'a [InboxRunMail],
    briefs: Vec<&'a RoundBrief>,
    tasks: usize,
    delegations: usize,
    matters: usize,
    session_by_message: HashMap<MessageId, &'a Session>,
    facts_by_message: HashMap<MessageId, Vec<&'a Fact>>,
    fact_by_id: HashMap<FactId, &'a Fact>,
}

impl<'a> Pages<'a> {
    fn new(records: &AuditRecords<'a>) -> Self {
        let mut sessions: Vec<&Session> = records.sessions.iter().collect();
        sessions.sort_by_key(|session| session.opened_at);
        let mut facts: Vec<&Fact> = records.facts.iter().collect();
        facts.sort_by_key(|fact| fact.valid_from);
        let mut threads: Vec<&Thread> = records.threads.values().collect();
        threads.sort_by_key(|thread| thread.name.to_lowercase());
        let mut subjects = vec![Subject::User];
        let addressed = records.addresses.iter().map(|(_, id)| *id);
        for id in facts.iter().flat_map(|fact| fact.relations()).chain(addressed) {
            if !subjects.contains(&Subject::Relation(id)) {
                subjects.push(Subject::Relation(id));
            }
        }
        let session_by_message = sessions
            .iter()
            .flat_map(|session| session.messages.iter().map(move |m| (m.id(), *session)))
            .collect();
        let mut facts_by_message: HashMap<MessageId, Vec<&Fact>> = HashMap::new();
        for fact in &facts {
            facts_by_message.entry(fact.message_id).or_default().push(fact);
        }
        let fact_by_id = facts.iter().map(|fact| (fact.id, *fact)).collect();
        let mut disclosures: Vec<&Disclosure> = records.disclosures.iter().collect();
        disclosures.sort_by_key(|disclosure| disclosure.disclosed_at);
        let mut mail_assist: Vec<&MailAssistEntry> = records.mail_assist.iter().collect();
        mail_assist.sort_by(|a, b| {
            (a.updated_at, &a.mail_id, a.kind.name()).cmp(&(b.updated_at, &b.mail_id, b.kind.name()))
        });
        let mut mail_runs: Vec<&MailAssistRun> = records.mail_runs.iter().collect();
        mail_runs.sort_by_key(|r| r.started_at);
        let mut mail_failures: Vec<&MailAssistFailure> = records.mail_failures.iter().collect();
        mail_failures.sort_by(|a, b| (&a.mail_id, a.kind.name()).cmp(&(&b.mail_id, b.kind.name())));
        let mut briefs: Vec<&RoundBrief> = records.briefs.iter().collect();
        briefs.sort_by_key(|b| (b.written_at, b.round_id));
        Self {
            sessions,
            facts,
            threads,
            subjects,
            thread_by_id: records.threads,
            summaries: records.summaries,
            session_states: records.session_states,
            disclosures,
            focus: focus_by_day(records.sessions, records.place),
            exchanges: records.exchanges,
            relations: records.relations,
            addresses: records.addresses,
            mail_assist,
            mail_runs,
            mail_failures,
            inbox_runs: records.inbox_runs,
            inbox_mails: records.inbox_mails,
            briefs,
            tasks: records.tasks.len(),
            delegations: records.delegations.len(),
            matters: records.matters.len(),
            session_by_message,
            facts_by_message,
            fact_by_id,
        }
    }

    fn statements_of(&self, id: MessageId) -> &[&'a Fact] {
        self.facts_by_message.get(&id).map_or(&[], Vec::as_slice)
    }

    fn thread_facts(&self, id: ThreadId) -> (Vec<&'a Fact>, Vec<&'a Fact>) {
        self.facts.iter().filter(|fact| fact.thread_id == Some(id)).partition(|fact| fact.is_current())
    }

    fn index(&self) -> AuditPage {
        let mut body = format!("## Sessions · {}\n\n", self.sessions.len());
        for session in &self.sessions {
            // The link reads as the client names a Session: its own name, else its Thread's, else "Session".
            let thread = session
                .thread_id
                .and_then(|id| self.thread_by_id.get(&id))
                .map(|thread| thread.name.as_str());
            let name = session.title.as_deref().or(thread).unwrap_or("Session");
            let count = session.messages.len();
            let _ = writeln!(
                body,
                "- [[{}|{}]] · {} · {count} message{}{}",
                session_title(session),
                link_safe(name),
                session.opened_at.format("%-d %b"),
                if count == 1 { "" } else { "s" },
                if session.closed_at.is_none() { " · *open*" } else { "" }
            );
        }
        let _ = write!(body, "\n## Threads · {}\n\n", self.threads.len());
        for thread in &self.threads {
            let (current, superseded) = self.thread_facts(thread.id);
            let _ = writeln!(
                body,
                "- {} · current Facts: {} · superseded: {}",
                link(&thread_title(thread)),
                current.len(),
                superseded.len()
            );
        }
        let _ = write!(body, "\n## Subjects · {}\n\n", self.subjects.len());
        for subject in &self.subjects {
            let count = self.facts.iter().filter(|fact| is_about(fact, *subject)).count();
            let _ = writeln!(body, "- {} · Facts: {count}", link(&self.subject_title(*subject)));
        }
        if !self.focus.is_empty() {
            let _ = write!(body, "\n## {FOCUS} ({})\n\n- {}\n", self.focus.len(), link(FOCUS));
        }
        if !self.disclosures.is_empty() {
            let _ =
                write!(body, "\n## Disclosures · {}\n\n- {}\n", self.disclosures.len(), link(DISCLOSURES));
        }
        if !self.mail_assist.is_empty() || !self.mail_runs.is_empty() || !self.mail_failures.is_empty() {
            let _ = write!(
                body,
                "\n## {MAIL_ASSIST} ({})\n\n- {} · Runs: {}\n",
                self.mail_assist.len(),
                link(MAIL_ASSIST),
                self.mail_runs.len()
            );
        }
        if !self.inbox_runs.is_empty() {
            let _ = write!(body, "\n## {INBOX_RUNS} ({})\n\n- {}\n", self.inbox_runs.len(), link(INBOX_RUNS));
        }
        if !self.briefs.is_empty() {
            let _ = write!(body, "\n## {DEVELOPMENTS} ({})\n\n- {}\n", self.briefs.len(), link(DEVELOPMENTS));
        }
        if self.tasks > 0 {
            let _ = write!(body, "\n## {TASKS} ({})\n\n- {}\n", self.tasks, link(TASKS));
        }
        if self.delegations > 0 {
            let _ = write!(body, "\n## {DELEGATIONS} ({})\n\n- {}\n", self.delegations, link(DELEGATIONS));
        }
        if self.matters > 0 {
            let _ = write!(body, "\n## {MATTERS} ({})\n\n- {}\n", self.matters, link(MATTERS));
        }
        page("Index".into(), "Index.md".into(), body)
    }

    fn session_page(&self, session: &Session) -> AuditPage {
        let title = session_title(session);
        let mut body = format!("Opened {}", minute(session.opened_at));
        if let Some(closed_at) = session.closed_at {
            let _ = write!(body, ", closed {}", minute(closed_at));
        }
        let _ = writeln!(body, ".\n\nThread: {}", self.thread_link(session.thread_id));
        if let Some(title) = &session.title {
            let _ = writeln!(body, "\nTitle: {title}");
        }
        if let Some(state) = self.session_states.get(&session.id) {
            session_state(&mut body, state);
        }
        if let Some(focus) = self.focus.iter().find(|focus| focus.session.id == session.id) {
            let _ =
                writeln!(body, "\nCheck-in: its answer is the focus of {}, in {}.", focus.day, link(FOCUS));
        }
        for message in &session.messages {
            // An erased result is blank: nothing of it is left to show.
            for exchange in self.exchanges.get(&message.id()).into_iter().flatten() {
                if !exchange.exchange.result.trim().is_empty() {
                    let _ = write!(
                        body,
                        "\n## Connector · {}\n\n{}\n",
                        exchange.exchange.call.name.replacen('_', " ", 1),
                        quote(&exchange.exchange.result)
                    );
                }
            }
            let _ = write!(
                body,
                "\n## {}\n\n{}\n\n{}\n\n",
                heading(message),
                minute(message.authored_at()),
                quote(message.text())
            );
            match message {
                Message::User(user) => {
                    self.fact_list(&mut body, "Statements:", "No Statements.", self.statements_of(user.id))
                }
                Message::Assistant(reply) => {
                    let recalled: Vec<&Fact> =
                        reply.recalled.iter().filter_map(|id| self.fact_by_id.get(id).copied()).collect();
                    self.fact_list(&mut body, "Recalled:", "Recalled nothing.", &recalled);
                    let sent: Vec<&&Disclosure> =
                        self.disclosures.iter().filter(|d| d.reply_id == Some(reply.id)).collect();
                    if !sent.is_empty() {
                        body.push_str("\nSent out:\n\n");
                        for disclosure in sent {
                            let _ = writeln!(body, "- {}", self.disclosure_line(disclosure));
                        }
                    }
                }
                Message::Exchange(_) => {}
            }
        }
        page(title.clone(), format!("Sessions/{title}.md"), body)
    }

    fn thread_page(&self, thread: &Thread) -> AuditPage {
        let title = thread_title(thread);
        let mut body = String::from("## Thread summary\n\n");
        match self.summaries.get(&thread.id) {
            None => body.push_str("None.\n"),
            Some(summary) => {
                let _ = write!(body, "{}\n\n", quote(&summary.text));
                let made_from: Vec<&Fact> =
                    self.facts.iter().filter(|fact| summary.made_from.contains(&fact.id)).copied().collect();
                self.fact_list(&mut body, "Made from:", "Made from no Facts.", &made_from);
            }
        }
        let (current, superseded) = self.thread_facts(thread.id);
        body.push_str("\n## Current Facts\n\n");
        self.fact_lines(&mut body, &current);
        body.push_str("\n## Superseded Facts\n\n");
        self.fact_lines(&mut body, &superseded);
        body.push_str("\n## Sessions\n\n");
        let used: Vec<&&Session> = self
            .sessions
            .iter()
            .filter(|session| {
                session.thread_id == Some(thread.id)
                    || session.messages.iter().any(|m| {
                        self.statements_of(m.id()).iter().any(|fact| fact.thread_id == Some(thread.id))
                    })
            })
            .collect();
        if used.is_empty() {
            body.push_str("None.\n");
        }
        for session in used {
            let _ = writeln!(body, "- {}", link(&session_title(session)));
        }
        page(title.clone(), format!("Threads/{title}.md"), body)
    }

    fn subject_page(&self, subject: Subject) -> AuditPage {
        let title = self.subject_title(subject);
        let about: Vec<&Fact> = self.facts.iter().filter(|fact| is_about(fact, subject)).copied().collect();
        let mut body = String::new();
        let addresses: Vec<&str> = self
            .addresses
            .iter()
            .filter(|(_, id)| subject == Subject::Relation(*id))
            .map(|(address, _)| address.as_str())
            .collect();
        if !addresses.is_empty() {
            let _ = writeln!(body, "Mail addresses you gave this person: {}\n", addresses.join(", "));
        }
        if about.is_empty() {
            body.push_str("No Facts.\n");
        }
        let mut groups: Vec<(Option<ThreadId>, Vec<&Fact>)> = Vec::new();
        for fact in about {
            match groups.iter_mut().find(|(thread_id, _)| *thread_id == fact.thread_id) {
                Some((_, group)) => group.push(fact),
                None => groups.push((fact.thread_id, vec![fact])),
            }
        }
        for (i, (thread_id, thread_facts)) in groups.iter().enumerate() {
            if i > 0 {
                body.push('\n');
            }
            let _ = write!(body, "## {}\n\n", self.thread_name(*thread_id));
            self.fact_lines(&mut body, thread_facts);
        }
        page(title.clone(), format!("Subjects/{title}.md"), body)
    }

    fn subject_title(&self, subject: Subject) -> String {
        match subject {
            Subject::User => "The user".into(),
            Subject::Relation(id) => match self.relations.get(&id) {
                Some(relation) => format!("Relation {} {}", link_safe(&relation.name), &id.to_string()[..4]),
                None => format!("Relation {}", &id.to_string()[..4]),
            },
        }
    }

    /// Each day's focus, as the assistant reminds the user of it on that day.
    fn focus_page(&self) -> Option<AuditPage> {
        if self.focus.is_empty() {
            return None;
        }
        let mut body = String::new();
        for (i, focus) in self.focus.iter().enumerate() {
            if i > 0 {
                body.push('\n');
            }
            let _ = write!(
                body,
                "## {}\n\n{}\n\nThe answer to the check-in: {}\n",
                focus.day,
                quote(focus.text),
                self.message_link(focus.message)
            );
        }
        Some(page(FOCUS.into(), format!("{FOCUS}.md"), body))
    }

    fn disclosures_page(&self) -> Option<AuditPage> {
        if self.disclosures.is_empty() {
            return None;
        }
        let mut body = String::new();
        for disclosure in &self.disclosures {
            let _ = writeln!(body, "- {}", self.disclosure_line(disclosure));
        }
        Some(page(DISCLOSURES.into(), format!("{DISCLOSURES}.md"), body))
    }

    fn inbox_runs_page(&self) -> Option<AuditPage> {
        if self.inbox_runs.is_empty() {
            return None;
        }
        let mut blocks = Vec::new();
        for run in self.inbox_runs {
            let mut block = format!(
                "## Run {} · {} · started {} · {} · {}\n",
                run.id,
                run.origin.name(),
                minute(run.started_at),
                run.ended_at.map_or("not ended".into(), |at| format!("ended {}", minute(at))),
                run.outcome.map_or("no outcome", |outcome| outcome.name()),
            );
            if run.older_not_read {
                block.push_str("\nOlder mail was not read.\n");
            }
            if let Some(summary) = &run.summary {
                let _ = write!(block, "\n{}\n", quote(summary));
            }
            let mails: Vec<&InboxRunMail> = self.inbox_mails.iter().filter(|m| m.run_id == run.id).collect();
            if !mails.is_empty() {
                block.push('\n');
            }
            for mail in mails {
                let _ = writeln!(
                    block,
                    "- {} · thread {} · {} · {}",
                    mail.mail_id,
                    mail.thread_id,
                    mail.state.name(),
                    mail.closed_as.map_or("open".into(), |closed| {
                        format!(
                            "{}{}",
                            closed.name(),
                            mail.closed_at.map_or(String::new(), |at| format!(" {}", minute(at)))
                        )
                    })
                );
            }
            blocks.push(block);
        }
        Some(page(INBOX_RUNS.into(), format!("{INBOX_RUNS}.md"), blocks.join("\n")))
    }

    fn mail_assist_page(&self) -> Option<AuditPage> {
        if self.mail_assist.is_empty() && self.mail_runs.is_empty() && self.mail_failures.is_empty() {
            return None;
        }
        let mut blocks: Vec<String> = self
            .mail_assist
            .iter()
            .map(|row| {
                format!(
                    "{} · thread {} · {} · {} · {} · created {} · updated {}\n\n{}\n",
                    row.mail_id,
                    row.thread_id,
                    row.kind.name(),
                    row.origin.map_or("origin unknown".into(), |o| format!("asked by the {}", o.name())),
                    row.model.as_deref().unwrap_or("no model"),
                    minute(row.created_at),
                    minute(row.updated_at),
                    quote(&row.body)
                )
            })
            .collect();
        if !self.mail_runs.is_empty() {
            let mut runs = String::from("## Runs\n\n");
            for run in &self.mail_runs {
                let counts = if run.task == "sweep" {
                    format!("deleted {} · blanked {}", run.deleted, run.blanked)
                } else {
                    format!("handled {} · skipped {}", run.handled, run.skipped)
                };
                let _ = writeln!(
                    runs,
                    "- {} · started {} · ended {} · {} · {counts}",
                    run.task,
                    minute(run.started_at),
                    minute(run.ended_at),
                    run.outcome.name()
                );
            }
            blocks.push(runs);
        }
        if !self.mail_failures.is_empty() {
            let mut failures = String::from("## Failures\n\n");
            for failure in &self.mail_failures {
                let _ = writeln!(
                    failures,
                    "- {} · {} · tries: {} · {} · last {}",
                    failure.mail_id,
                    failure.kind.name(),
                    failure.tries,
                    failure.cause.name(),
                    minute(failure.last_failed_at)
                );
            }
            blocks.push(failures);
        }
        Some(page(MAIL_ASSIST.into(), format!("{MAIL_ASSIST}.md"), blocks.join("\n")))
    }

    fn developments_page(&self) -> Option<AuditPage> {
        if self.briefs.is_empty() {
            return None;
        }
        let blocks: Vec<String> = self
            .briefs
            .iter()
            .map(|b| {
                let mut head = format!("Written {}", minute(b.written_at));
                if let Some(model) = &b.model {
                    let _ = write!(head, " · {model}");
                }
                if b.from_mail {
                    head.push_str(" · read mail");
                }
                format!("{head}\n\n{}\n", quote(&b.text))
            })
            .collect();
        Some(page(DEVELOPMENTS.into(), format!("{DEVELOPMENTS}.md"), blocks.join("\n")))
    }

    /// Each task under its title, the name the user gave it or the start of its prompt, with its prompt, trigger and
    /// scope (`describe` names Gmail), then its kept runs, oldest first, with why a failed one failed and the Session
    /// each posted in.
    fn tasks_page(&self, records: &AuditRecords<'_>) -> Option<AuditPage> {
        if records.tasks.is_empty() {
            return None;
        }
        let blocks: Vec<String> = records
            .tasks
            .iter()
            .map(|task| {
                let mut block = format!(
                    "## {}\n\nCreated {} · {}{}\n\n{}\n",
                    task.title(),
                    minute(task.created_at),
                    task.describe(records.place.zone),
                    if task.scope.is_empty() { " · local only" } else { "" },
                    quote(&task.prompt)
                );
                let mut runs: Vec<&TaskRun> =
                    records.task_runs.iter().filter(|r| r.task_id == task.id).collect();
                runs.sort_by_key(|run| run.started_at);
                if !runs.is_empty() {
                    block.push('\n');
                }
                for run in runs {
                    let session = run
                        .session_id
                        .as_ref()
                        .and_then(|id| self.sessions.iter().find(|s| &s.id == id))
                        .map(|s| format!(" · {}", link(&session_title(s))))
                        .unwrap_or_default();
                    let failure = run.failure.map(|f| format!(" ({})", f.name())).unwrap_or_default();
                    let _ = writeln!(
                        block,
                        "- {} · {}{failure}{session}",
                        minute(run.started_at),
                        run.outcome.name()
                    );
                }
                block
            })
            .collect();
        Some(page(TASKS.into(), format!("{TASKS}.md"), blocks.join("\n")))
    }

    fn disclosure_line(&self, disclosure: &Disclosure) -> String {
        let destination = disclosure.destination.as_ref().map(|d| format!(" → {d}")).unwrap_or_default();
        format!(
            "{} · {} {} · {}{destination} · {} · {}",
            minute(disclosure.disclosed_at),
            disclosure.connector,
            disclosure.tool,
            disclosure.arguments,
            disclosure.choice.name().to_lowercase(),
            disclosure.reply_id.map_or_else(|| "no Session".to_string(), |reply| self.message_link(reply))
        )
    }

    fn fact_list(&self, body: &mut String, label: &str, none: &str, facts: &[&Fact]) {
        if facts.is_empty() {
            let _ = writeln!(body, "{none}");
        } else {
            let _ = write!(body, "{label}\n\n");
            self.fact_lines(body, facts);
        }
    }

    fn fact_lines(&self, body: &mut String, facts: &[&Fact]) {
        if facts.is_empty() {
            body.push_str("None.\n");
        }
        for fact in facts {
            let _ = writeln!(body, "- {}", self.fact_line(fact));
        }
    }

    fn fact_line(&self, fact: &Fact) -> String {
        let interval =
            format!("{} – {}", minute(fact.valid_from), fact.valid_to.map_or("current".to_string(), minute));
        let provenance = if fact.provenance == Provenance::Inferred {
            "**inferred**".to_string()
        } else {
            fact.provenance.name().to_string()
        };
        let part = match fact.part {
            None => String::new(),
            Some(part) => format!("{} · ", part_name(part)),
        };
        format!(
            "{interval} · {provenance} · {part}{} · {} · {}",
            fact.statement,
            self.message_link(fact.message_id),
            self.thread_link(fact.thread_id)
        )
    }

    fn message_link(&self, id: MessageId) -> String {
        match self.session_by_message.get(&id) {
            None => format!("Message {}", &id.to_string()[..8]),
            Some(session) => {
                let message = session.messages.iter().find(|m| m.id() == id).expect("indexed message");
                link(&format!("{}#{}", session_title(session), heading(message)))
            }
        }
    }

    fn thread_link(&self, id: Option<ThreadId>) -> String {
        id.and_then(|id| self.thread_by_id.get(&id)).map_or(NO_THREAD.to_string(), |t| link(&thread_title(t)))
    }

    fn thread_name(&self, id: Option<ThreadId>) -> &str {
        id.and_then(|id| self.thread_by_id.get(&id)).map_or(NO_THREAD, |t| t.name.as_str())
    }
}

/// Part 6 of Context Assembly as the last Extraction of the Session wrote it (ADR 0012): only what it holds.
fn session_state(body: &mut String, state: &SessionState) {
    if let Some(intent) = &state.intent {
        let _ = writeln!(body, "\nIntent: {intent}");
    }
    if let Some(language) = &state.language {
        let _ = writeln!(body, "\nLanguage: {language}");
    }
    for (label, items) in [
        ("Constraints", &state.constraints),
        ("Removed constraints", &state.removed_constraints),
        ("Decisions", &state.decisions),
        ("Open questions", &state.open_questions),
    ] {
        if !items.is_empty() {
            let _ = write!(body, "\n{label}:\n\n");
            for item in items {
                let _ = writeln!(body, "- {item}");
            }
        }
    }
}

fn part_name(part: ModelPart) -> &'static str {
    match part {
        ModelPart::Preference => "Preference",
        ModelPart::Backstory => "Backstory",
        ModelPart::Term => "Term",
    }
}

/// Every kept Matter as the user saw it, where it came from, and the answer with what came of it.
fn matters_page(matters: &[Matter]) -> Option<AuditPage> {
    let blocks: Vec<String> = matters
        .iter()
        .map(|matter| {
            let sources: Vec<String> =
                matter.sources.iter().map(|s| format!("{} \"{}\"", s.kind.name(), s.label)).collect();
            let mut block = format!(
                "## {}\n\n{} · {} · from {}\n\n{}\n\n",
                matter.title,
                minute(matter.opened_at),
                matter.state.name(),
                sources.join(", "),
                quote(&matter.context)
            );
            if let Some(name) = &matter.waiting_for {
                let _ = writeln!(block, "- waiting for {name}");
            }
            for (index, option) in matter.options.iter().enumerate() {
                let advice = if matter.recommended == Some(index) { " (recommended)" } else { "" };
                let _ = writeln!(block, "- option: {}{advice} · {}", option.label, option.consequence);
            }
            if let Some(answer) = &matter.answer {
                let label =
                    answer.option.and_then(|index| matter.options.get(index)).map(|o| o.label.as_str());
                let said: Vec<&str> = label.into_iter().chain(answer.text.as_deref()).collect();
                let _ = writeln!(block, "- answer: {}", said.join(" · "));
                if let Some(message) = &answer.message {
                    let _ = writeln!(block, "- message:\n\n{}\n", quote(message));
                }
            }
            if let Some(outcome) = &matter.outcome {
                let _ = writeln!(block, "- outcome: {outcome}");
            }
            block
        })
        .collect();
    (!blocks.is_empty()).then(|| page(MATTERS.into(), format!("{MATTERS}.md"), blocks.join("\n")))
}

fn page(title: String, path: String, body: String) -> AuditPage {
    AuditPage { markdown: format!("# {title}\n\n{body}"), path, title }
}

fn session_title(session: &Session) -> String {
    format!("Session {} {}", day(session.opened_at), session.id.0.chars().take(4).collect::<String>())
}

fn thread_title(thread: &Thread) -> String {
    format!("Thread {} {}", link_safe(&thread.name), &thread.id.to_string()[..4])
}

/// A link Fact is about both Relations it joins.
fn is_about(fact: &Fact, subject: Subject) -> bool {
    match subject {
        Subject::User => fact.subject == Subject::User,
        Subject::Relation(id) => fact.relations().contains(&id),
    }
}

fn heading(message: &Message) -> String {
    let author = if matches!(message, Message::User(_)) { "User" } else { "Assistant" };
    format!("{author} · {}", &message.id().to_string()[..8])
}

fn link(target: &str) -> String {
    format!("[[{target}]]")
}

fn quote(text: &str) -> String {
    text.split('\n')
        .map(|line| if line.is_empty() { ">".to_string() } else { format!("> {line}") })
        .collect::<Vec<_>>()
        .join("\n")
}

// A Thread or Relation name is written by the model; these characters would end a link or a vault path early.
fn link_safe(name: &str) -> String {
    static UNSAFE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\[\]#|^\\/:]").expect("valid pattern"));
    UNSAFE.replace_all(name, " ").into_owned()
}
