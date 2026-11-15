//! The Audit Export: every Session, Thread and Subject as linked Markdown pages, rendered by templates on read. It
//! hides nothing, so inferred and superseded Facts and the Thread summaries render. The first page is the index.

use std::collections::HashMap;
use std::fmt::Write;
use std::sync::LazyLock;

use regex::Regex;

use crate::connector::Disclosure;
use crate::context::SessionState;
use crate::format::{day, minute};
use crate::mail::MailAssistEntry;
use crate::model::{
    ConnectorExchange, Fact, FactId, Message, MessageId, Provenance, Relation, RelationId, Session,
    SessionId, Subject, Thread, ThreadId, ThreadSummary,
};
use crate::round::Suggestion;

const NO_THREAD: &str = "No thread";
const DISCLOSURES: &str = "Disclosures";
const MAIL_ASSIST: &str = "Mail assist";
const SUGGESTIONS: &str = "Suggestions";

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
    /// What the assistant stored about the user's mail (ADR 0038).
    pub mail_assist: &'a [MailAssistEntry],
    /// What Rounds suggested, in every status (ADR 0040).
    pub suggestions: &'a [Suggestion],
}

pub fn audit_export(records: &AuditRecords<'_>) -> Vec<AuditPage> {
    let pages = Pages::new(records);
    let mut result = vec![pages.index()];
    result.extend(pages.sessions.iter().map(|session| pages.session_page(session)));
    result.extend(pages.threads.iter().map(|thread| pages.thread_page(thread)));
    result.extend(pages.subjects.iter().map(|subject| pages.subject_page(*subject)));
    result.extend(pages.disclosures_page());
    result.extend(pages.mail_assist_page());
    result.extend(pages.suggestions_page());
    result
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
    exchanges: &'a HashMap<MessageId, Vec<ConnectorExchange>>,
    relations: &'a HashMap<RelationId, Relation>,
    mail_assist: Vec<&'a MailAssistEntry>,
    suggestions: Vec<&'a Suggestion>,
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
        for id in facts.iter().flat_map(|fact| fact.relations()) {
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
        let mut suggestions: Vec<&Suggestion> = records.suggestions.iter().collect();
        suggestions.sort_by_key(|s| (s.created_at, s.id));
        Self {
            sessions,
            facts,
            threads,
            subjects,
            thread_by_id: records.threads,
            summaries: records.summaries,
            session_states: records.session_states,
            disclosures,
            exchanges: records.exchanges,
            relations: records.relations,
            mail_assist,
            suggestions,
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
        let mut body = format!("## Sessions ({})\n\n", self.sessions.len());
        for session in &self.sessions {
            let statements: usize = session.messages.iter().map(|m| self.statements_of(m.id()).len()).sum();
            let _ = writeln!(
                body,
                "- {} · {} · Messages: {} · Statements: {statements}",
                link(&session_title(session)),
                self.thread_name(session.thread_id),
                session.messages.len()
            );
        }
        let _ = write!(body, "\n## Threads ({})\n\n", self.threads.len());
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
        let _ = write!(body, "\n## Subjects ({})\n\n", self.subjects.len());
        for subject in &self.subjects {
            let count = self.facts.iter().filter(|fact| is_about(fact, *subject)).count();
            let _ = writeln!(body, "- {} · Facts: {count}", link(&self.subject_title(*subject)));
        }
        if !self.disclosures.is_empty() {
            let _ =
                write!(body, "\n## Disclosures ({})\n\n- {}\n", self.disclosures.len(), link(DISCLOSURES));
        }
        if !self.mail_assist.is_empty() {
            let _ =
                write!(body, "\n## {MAIL_ASSIST} ({})\n\n- {}\n", self.mail_assist.len(), link(MAIL_ASSIST));
        }
        if !self.suggestions.is_empty() {
            let _ =
                write!(body, "\n## {SUGGESTIONS} ({})\n\n- {}\n", self.suggestions.len(), link(SUGGESTIONS));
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
        if let Some(intent) = self.session_states.get(&session.id).and_then(|state| state.intent.as_ref()) {
            let _ = writeln!(body, "\nIntent: {intent}");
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
                        self.disclosures.iter().filter(|d| d.reply_id == reply.id).collect();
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

    fn mail_assist_page(&self) -> Option<AuditPage> {
        if self.mail_assist.is_empty() {
            return None;
        }
        let blocks: Vec<String> = self
            .mail_assist
            .iter()
            .map(|row| {
                format!(
                    "{} · thread {} · {} · {} · created {} · updated {}\n\n{}\n",
                    row.mail_id,
                    row.thread_id,
                    row.kind.name(),
                    row.model.as_deref().unwrap_or("no model"),
                    minute(row.created_at),
                    minute(row.updated_at),
                    quote(&row.body)
                )
            })
            .collect();
        Some(page(MAIL_ASSIST.into(), format!("{MAIL_ASSIST}.md"), blocks.join("\n")))
    }

    fn suggestions_page(&self) -> Option<AuditPage> {
        if self.suggestions.is_empty() {
            return None;
        }
        let blocks: Vec<String> = self
            .suggestions
            .iter()
            .map(|s| {
                let mut head =
                    format!("{} · {} · created {}", s.kind.name(), s.status.name(), minute(s.created_at));
                if let Some(at) = s.status_at {
                    let _ = write!(head, " · answered {}", minute(at));
                }
                if let Some(until) = s.snooze_until {
                    let _ = write!(head, " · snoozed until {}", minute(until));
                }
                let refs: Vec<String> = s
                    .refs
                    .iter()
                    .map(|r| match &r.text {
                        Some(text) => format!("{} {} · {text}", r.kind.name(), r.path),
                        None => format!("{} {}", r.kind.name(), r.path),
                    })
                    .collect();
                let mut block =
                    format!("{head}\n\n**{}**\n\n{}\n\nWhy: {}\n", s.title, quote(&s.body), s.rationale);
                for reference in refs {
                    let _ = writeln!(block, "- {reference}");
                }
                if let Some(feedback) = &s.feedback {
                    let _ = write!(block, "\nFeedback:\n\n{}\n", quote(feedback));
                }
                block
            })
            .collect();
        Some(page(SUGGESTIONS.into(), format!("{SUGGESTIONS}.md"), blocks.join("\n")))
    }

    fn disclosure_line(&self, disclosure: &Disclosure) -> String {
        format!(
            "{} · {} {} · {} · {} · {}",
            minute(disclosure.disclosed_at),
            disclosure.connector,
            disclosure.tool,
            disclosure.arguments,
            disclosure.choice.name().to_lowercase(),
            self.message_link(disclosure.reply_id)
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
        format!(
            "{interval} · {provenance} · {} · {} · {}",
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
