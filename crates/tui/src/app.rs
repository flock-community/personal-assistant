use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, SecondsFormat, Utc};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use uuid::Uuid;

use crate::api::{
    AuditPage, Calendar, CalendarEvent, FailureReason, Heading, MailAssist, MailListing, MailMessage,
    MailSummary, MailVerdict, MemoryShortfall, Message, ModelHealth, ModelList, Receipt, ReplyEvent,
    ReplyEventKind, ReplyStats, SendMessages, Session, SessionSummary, UserMessageInput, clock_of,
};
use crate::input::Prompt;
use crate::markdown::render_markdown;
use crate::palette::{CARNELIAN, FAIENCE, FAINT, GOLD, GOLD_DIM, LAPIS, MUTED, RULE};
use crate::reply::{self, Draft};
use pa_contract::model::{
    client_group_ref::ClientGroupRef, instant::Instant as WireInstant, mail_auth::MailAuth,
    message_id::MessageId as WireMessageId, session_id::SessionId as WireSessionId,
};

pub const COMMANDS: [&str; 14] = [
    "/help",
    "/new",
    "/onboarding",
    "/sessions",
    "/model",
    "/name",
    "/retry",
    "/agenda",
    "/mail",
    "/close",
    "/notebook",
    "/audit",
    "/quit",
    "/exit",
];

const HELP_LINES: [(&str, &str); 13] = [
    ("/help", "this help"),
    ("/new", "open a new Session (also Ctrl+N)"),
    ("/onboarding", "open the Onboarding Session"),
    ("/sessions", "return to another open Session (also Ctrl+O)"),
    ("/model", "switch the model; /model <name> switches directly"),
    ("/name", "rename the assistant: /name <new name>"),
    ("/retry", "ask again for the reply that failed"),
    ("/agenda", "list the coming events of the calendar"),
    ("/mail", "read your mail; /mail <gmail query> searches, e.g. /mail from:anna"),
    ("/close", "close this Session; the next Message opens a new one"),
    ("/notebook", "read the Notebook"),
    ("/audit", "read the Audit Export"),
    ("/quit", "quit (also Ctrl+Q)"),
];

const KEY_LINES: [(&str, &str); 7] = [
    (
        "Esc",
        "interrupt the reply being written; close the Notebook, the Audit Export, the Mail, the Session list or the Model picker",
    ),
    (
        "↑/↓ 1-9 ⏎",
        "in Mail: move, type a number, read the mail; d discusses it in chat; Esc goes back to the list",
    ),
    ("Ctrl+O", "open Sessions"),
    ("Ctrl+N", "new Session"),
    ("Ctrl+B", "show or hide the sidebar"),
    ("Ctrl+Q", "quit"),
    ("↑ / ↓", "earlier Messages in the prompt · PgUp/PgDn scrolls"),
];

const TOAST_FOR: Duration = Duration::from_secs(4);
pub const SIDEBAR_MIN_WIDTH: u16 = 90;
pub const SIDEBAR_WIDTH: u16 = 34;
const PAGE_STEP: usize = 10;
/// The AGENDA rows of the sidebar, the same as the React client's (client/src/ui/agenda.ts).
pub const AGENDA_ROWS: usize = 6;
pub const AGENDA_TITLE: usize = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    You,
    Assistant,
    Info,
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    /// Streams as plain text; turned into markdown once the reply is stored.
    Streaming(String),
    Lines(Vec<Line<'static>>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    Chat {
        role: Role,
        label: String,
        when: String,
        body: Body,
        meta: String,
        /// The user's Message whose reply was stopped with CancelReply.
        interrupted: bool,
    },
    /// Pushes the previous Session out of view while keeping it in the scrollback.
    Spacer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Idle,
    Working,
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Key(KeyEvent),
    Paste(String),
    Resize(u16),
    Tick {
        now: Instant,
        clock: String,
    },
    PollDue,
    RefreshDue,
    /// A Session opened, or one the user returned to.
    Shown(Result<Session, String>),
    Polled(Result<Session, String>),
    Sent {
        message_id: String,
        result: Result<Receipt, String>,
    },
    Closed(Result<Session, String>),
    Sessions(Result<Vec<SessionSummary>, String>),
    StreamUp,
    StreamDown,
    Reply(ReplyEvent),
    Notebook(Result<String, String>),
    Audit(Result<Vec<AuditPage>, String>),
    Models(Result<ModelList, String>),
    /// The assistant's name (ADR 0055), as read and as the user renamed it.
    Named(Result<String, String>),
    Renamed(Result<String, String>),
    ModelSwitched(Result<ModelList, String>),
    /// Time to ask whether the model server has memory for the model (ADR 0052).
    HealthDue,
    Health(Result<ModelHealth, String>),
    /// None: nothing was left to answer.
    Retried(Result<Option<Receipt>, String>),
    Cancelled(Result<(), String>),
    Calendar(Result<Calendar, String>),
    Agenda(Result<Calendar, String>),
    /// The first page of a mail search, and the pages after it.
    Mail(Result<MailListing, String>),
    MailMore(Result<MailListing, String>),
    MailRead(Result<MailMessage, String>),
    /// What is stored for the mail with this id.
    MailAssist {
        id: String,
        result: Result<MailAssist, String>,
    },
    /// The Session DiscussMail opened.
    Discussed(Result<Session, String>),
}

/// What the UI asks of the backend; the driver runs these and answers with events.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    OpenSession {
        onboarding: bool,
    },
    LoadSession(String),
    Poll(String),
    Send(SendMessages),
    Close(String),
    ListSessions,
    /// Streams the replies of this Session, and of no other.
    Follow(Option<String>),
    Notebook,
    Audit,
    ListModels,
    SwitchModel(String),
    AssistantName,
    RenameAssistant(String),
    ModelHealth,
    Retry {
        session_id: String,
        answers: Vec<String>,
    },
    CancelReply(String),
    Calendar,
    Agenda,
    /// A page of the mailbox. `more` is true for a page after the first, which adds to the list on screen.
    Mail {
        query: String,
        after: Option<String>,
        more: bool,
    },
    MailRead(String),
    MailAssist(String),
    DiscussMail(String),
    Quit,
}

#[derive(Debug)]
pub struct Picker {
    /// `None` for the Session on screen while the backend leaves it out: nothing has been said in it yet.
    pub items: Vec<(Option<String>, String)>,
    pub current: Option<String>,
    pub selected: usize,
}

/// A picker for the available chat Models (ADR 0024).
#[derive(Debug)]
pub struct ModelPicker {
    pub items: Vec<String>,
    pub current: Option<String>,
    pub selected: usize,
}

/// The mail the user reads with /mail (ADR 0034): the list of a search, and one mail open from it.
#[derive(Debug)]
pub struct MailBox {
    pub query: String,
    pub items: Vec<MailSummary>,
    pub selected: usize,
    /// The digits typed to pick a row by its number.
    pub number: String,
    pub next: Option<String>,
    pub capped: bool,
    /// A page or a mail was asked for and has not come.
    pub waiting: bool,
    pub open: Option<Page>,
    /// The id of the mail in `open`.
    pub open_id: Option<String>,
}

#[derive(Debug)]
pub struct Page {
    pub title: &'static str,
    pub lines: Vec<Line<'static>>,
    pub scroll: usize,
}

pub fn ellipsize(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_string();
    }
    let mut out: String = text.chars().take(width.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// The date and time the event has in the configured place, sliced from `start` so this machine's zone cannot move it.
pub fn agenda_start(event: &CalendarEvent) -> String {
    let time = if event.all_day { "all day" } else { event.start.value.get(11..16).unwrap_or_default() };
    format!("{} {time:<7}", event.start.value.get(5..10).unwrap_or_default())
}

pub fn agenda_notice(calendar: Option<&Calendar>) -> Option<&'static str> {
    match calendar {
        Some(c) if !c.configured => Some("(not configured)"),
        Some(Calendar { events: Some(events), .. }) if events.is_empty() => Some("(nothing planned)"),
        Some(Calendar { events: Some(_), .. }) => None,
        _ => Some("(not read yet)"),
    }
}

fn muted(text: impl Into<String>) -> Vec<Line<'static>> {
    vec![Line::styled(text.into(), Style::new().fg(MUTED))]
}

/// The open Sessions in the backend's order, newest first. The one on screen is always listed.
pub fn session_list(sessions: &[SessionSummary], current: Option<&Session>) -> Vec<(Option<String>, String)> {
    let open: Vec<_> =
        sessions.iter().filter(|s| s.is_open()).map(|s| (Some(s.id().to_string()), s.label())).collect();
    match current {
        Some(c) if !open.iter().any(|(id, _)| id.as_deref() == Some(c.id())) => {
            let mut items = vec![(None, "New Session".to_string())];
            items.extend(open);
            items
        }
        _ => open,
    }
}

pub struct App {
    pub base_url: String,
    pub entries: Vec<Entry>,
    pub prompt: Prompt,
    pub session: Option<Session>,
    pub sessions: Vec<SessionSummary>,
    pub stats: Option<ReplyStats>,
    pub draft: Option<Draft>,
    pub picker: Option<Picker>,
    pub model_picker: Option<ModelPicker>,
    pub page: Option<Page>,
    pub mail: Option<MailBox>,
    pub current_model: Option<String>,
    pub assistant_name: String,
    /// Set while the model server has no memory for the model (ADR 0052).
    pub memory: Option<ModelHealth>,
    /// The Session and Messages of the last reply that failed, for /retry.
    failed: Option<(String, Vec<String>)>,
    /// The search the last /mail asked for, which its list keeps for the pages after the first.
    mail_query: String,
    pub calendar: Option<Calendar>,
    pub toast: Option<(String, Instant)>,
    pub backend_error: Option<String>,
    pub stream_live: bool,
    pub waiting_since: Option<Instant>,
    /// Lines scrolled up from the bottom; 0 follows the reply.
    pub scroll_back: usize,
    pub width: u16,
    pub now: Instant,
    pub clock: String,
    pub quit: bool,
    sidebar_override: Option<bool>,
    shown_any: bool,
    seen: HashSet<String>,
    /// The user's Messages in this Session, and the ones a stored reply answers.
    asked: Vec<String>,
    answered: HashSet<String>,
    /// The user's Messages whose reply was stopped: they stay unanswered, and no reply is awaited for them.
    interrupted: HashSet<String>,
    /// The entry that shows each of the user's Messages in this Session.
    shown_at: HashMap<String, usize>,
    /// Sent and not yet acknowledged: the entry that shows it, and its text.
    sending: HashMap<String, (usize, String)>,
    /// Esc came while a Message was still being sent: a cancel before it is stored would stop nothing.
    cancel_after_send: bool,
    /// Groups the Messages sent while no Session is open into the one the backend mints for them.
    group: String,
}

impl App {
    pub fn new(base_url: &str, now: Instant, clock: String) -> Self {
        let mut app = Self {
            base_url: base_url.to_string(),
            entries: Vec::new(),
            prompt: Prompt::default(),
            session: None,
            sessions: Vec::new(),
            stats: None,
            draft: None,
            picker: None,
            model_picker: None,
            page: None,
            mail: None,
            current_model: None,
            assistant_name: "Milo".into(),
            memory: None,
            failed: None,
            mail_query: String::new(),
            calendar: None,
            toast: None,
            backend_error: None,
            stream_live: false,
            waiting_since: None,
            scroll_back: 0,
            width: 0,
            now,
            clock,
            quit: false,
            sidebar_override: None,
            shown_any: false,
            seen: HashSet::new(),
            asked: Vec::new(),
            answered: HashSet::new(),
            interrupted: HashSet::new(),
            shown_at: HashMap::new(),
            sending: HashMap::new(),
            cancel_after_send: false,
            group: Uuid::new_v4().to_string(),
        };
        app.info(masthead(base_url));
        app
    }

    /// The user opens a Session (ADR 0011); the client does the same on start.
    pub fn start(&self) -> Vec<Effect> {
        vec![
            Effect::OpenSession { onboarding: false },
            Effect::ModelHealth,
            Effect::Calendar,
            Effect::AssistantName,
        ]
    }

    /// The status-bar warning while the model server has no memory for the model (ADR 0052).
    pub fn memory_label(&self) -> Option<String> {
        let health = self.memory.as_ref()?;
        health.shortfall.as_ref()?;
        Some(match health.waiting {
            0 => "MEM ✗".to_string(),
            n => format!("MEM ✗ · {n} waiting"),
        })
    }

    pub fn sidebar_shown(&self) -> bool {
        self.sidebar_override.unwrap_or(self.width >= SIDEBAR_MIN_WIDTH)
    }

    pub fn session_id(&self) -> Option<String> {
        self.session.as_ref().map(|s| s.id().to_string())
    }

    pub fn status(&self) -> (Status, &'static str) {
        if self.backend_error.is_some() {
            (Status::Error, "backend error")
        } else if self.waiting_since.is_some() {
            (Status::Working, "waiting for the reply")
        } else {
            (Status::Idle, "ready")
        }
    }

    fn unanswered(&self) -> bool {
        self.asked.iter().any(|id| !self.answered.contains(id) && !self.interrupted.contains(id))
    }

    /// A reply is awaited or still being written in the Session on screen.
    pub fn replying(&self) -> bool {
        self.waiting_since.is_some() || self.draft.as_ref().is_some_and(|d| !d.done)
    }

    /// The draft shows until a stored reply to the same Messages is on screen, so the text never blinks out.
    pub fn draft_entry(&self) -> Option<Entry> {
        let d = self.draft.as_ref().filter(|d| !d.text.is_empty())?;
        if d.answers.iter().any(|a| self.answered.contains(a)) {
            return None;
        }
        let body =
            if d.done { Body::Lines(render_markdown(&d.text)) } else { Body::Streaming(d.text.clone()) };
        Some(self.chat(Role::Assistant, self.clock.clone(), body))
    }

    pub fn handle(&mut self, event: Event) -> Vec<Effect> {
        let mut fx = Vec::new();
        match event {
            Event::Key(key) => self.key(key, &mut fx),
            Event::Paste(text)
                if self.page.is_none()
                    && self.mail.is_none()
                    && self.picker.is_none()
                    && self.model_picker.is_none() =>
            {
                self.prompt.insert(&text)
            }
            Event::Paste(_) => {}
            Event::Resize(width) => self.width = width,
            Event::Tick { now, clock } => {
                self.now = now;
                self.clock = clock;
                if self.toast.as_ref().is_some_and(|(_, until)| *until <= now) {
                    self.toast = None;
                }
            }
            Event::PollDue => {
                if let Some(id) = self.session_id().filter(|_| self.unanswered()) {
                    fx.push(Effect::Poll(id));
                }
            }
            Event::RefreshDue => fx.extend([Effect::ListSessions, Effect::Calendar]),
            Event::Shown(Ok(session)) => self.show(session, &mut fx),
            Event::Polled(Ok(session)) => self.polled(session),
            Event::Sent { message_id, result } => self.sent(&message_id, result, &mut fx),
            Event::Closed(Ok(session)) => self.closed(&session, &mut fx),
            Event::Sessions(Ok(sessions)) => {
                self.backend_error = None;
                self.sessions = sessions;
            }
            Event::Shown(Err(e)) | Event::Closed(Err(e)) | Event::Notebook(Err(e)) | Event::Audit(Err(e)) => {
                self.error(e)
            }
            Event::Polled(Err(e)) | Event::Sessions(Err(e)) => self.backend_error = Some(e),
            Event::StreamUp => {
                self.stream_live = true;
                self.draft = reply::on_reconnect(self.draft.take());
                fx.extend(self.session_id().map(Effect::Poll));
            }
            Event::StreamDown => self.stream_live = false,
            Event::Reply(event) => self.reply(event, &mut fx),
            Event::Notebook(Ok(markdown)) => {
                let mut lines = render_markdown(&markdown);
                if lines.is_empty() {
                    lines = muted("(the Notebook is empty)");
                }
                self.page = Some(Page { title: "NOTEBOOK", lines, scroll: 0 });
            }
            Event::Audit(Ok(pages)) => {
                self.page = Some(Page { title: "AUDIT EXPORT", lines: audit_lines(&pages), scroll: 0 })
            }
            Event::Calendar(Ok(calendar)) => self.calendar = Some(calendar),
            Event::Calendar(Err(_)) => {}
            Event::Agenda(Ok(calendar)) => {
                self.info(agenda_lines(&calendar));
                self.calendar = Some(calendar);
            }
            Event::Agenda(Err(e)) => self.error(e),
            Event::Mail(Ok(listing)) => self.mail_opened(listing),
            Event::MailMore(Ok(listing)) => self.mail_more(listing),
            Event::MailRead(Ok(message)) => self.mail_read(&message, &mut fx),
            Event::MailAssist { id, result } => self.mail_assist(&id, result),
            Event::Discussed(Ok(session)) => {
                self.mail = None;
                self.show(session, &mut fx);
            }
            Event::Discussed(Err(e)) => self.error(format!("Discuss in chat failed: {e}")),
            Event::Mail(Err(e)) => self.error(e),
            Event::MailMore(Err(e)) | Event::MailRead(Err(e)) => {
                if let Some(mail) = self.mail.as_mut() {
                    mail.waiting = false;
                }
                self.error(e);
            }
            Event::Models(Ok(list)) => self.open_model_picker(list),
            Event::Models(Err(e)) => self.error(friendly_model_error(&e)),
            Event::Named(Ok(name)) => self.assistant_name = name,
            Event::Named(Err(_)) => {}
            Event::Renamed(Ok(name)) => {
                self.info(muted(format!("Name: {name}")));
                self.assistant_name = name;
            }
            Event::Renamed(Err(e)) => self.error(e),
            Event::ModelSwitched(Ok(list)) => {
                self.current_model = list.current.clone();
                let name = list.current.as_deref().unwrap_or("(none)");
                self.info(muted(format!("Model: {name}")));
                fx.push(Effect::ModelHealth);
            }
            Event::ModelSwitched(Err(e)) => self.error(friendly_model_error(&e)),
            Event::HealthDue => fx.push(Effect::ModelHealth),
            Event::Health(Ok(health)) => self.memory = health.shortfall.is_some().then_some(health),
            // The indicator says what the backend said; a backend that does not answer shows as a backend error.
            Event::Health(Err(_)) => {}
            Event::Retried(Ok(Some(_))) => self.info(muted("Asking again…")),
            Event::Retried(Ok(None)) => {
                if !self.unanswered() {
                    self.waiting_since = None;
                }
                self.info(muted("Nothing left to retry: the reply is in."));
            }
            Event::Retried(Err(e)) => {
                self.waiting_since = None;
                self.error(format!("Retry failed: {e}"));
            }
            Event::Cancelled(Ok(())) => {}
            Event::Cancelled(Err(e)) => {
                self.toast = Some((format!("Could not interrupt: {e}"), self.now + TOAST_FOR));
            }
        }
        fx
    }

    fn show(&mut self, session: Session, fx: &mut Vec<Effect>) {
        self.backend_error = None;
        self.draft = None;
        self.stats = None;
        self.seen.clear();
        self.asked.clear();
        self.answered.clear();
        self.interrupted.clear();
        self.shown_at.clear();
        self.cancel_after_send = false;
        self.scroll_back = 0;
        if self.shown_any {
            self.push(Entry::Spacer);
        }
        self.shown_any = true;
        self.info(vec![Line::from(vec![
            Span::styled("── ", Style::new().fg(GOLD_DIM)),
            Span::styled(session.label(), Style::new().fg(GOLD)),
            Span::styled(
                format!(" · opened {} ──", clock_of(&session.opened_at.value)),
                Style::new().fg(GOLD_DIM),
            ),
        ])]);
        if session.messages.is_empty() {
            self.info(muted("A new Session. Say what is on your mind."));
        }
        for message in &session.messages {
            self.add(message);
        }
        self.waiting_since = self.unanswered().then_some(self.now);
        fx.push(Effect::Follow(Some(session.id().to_string())));
        fx.push(Effect::ListSessions);
        self.session = Some(session);
    }

    fn polled(&mut self, session: Session) {
        self.backend_error = None;
        if self.session_id().as_deref() != Some(session.id()) {
            return;
        }
        for message in &session.messages {
            self.add(message);
        }
        if !self.unanswered() {
            self.waiting_since = None;
        }
        if self.draft.as_ref().is_some_and(|d| {
            d.answers.iter().any(|a| self.answered.contains(a) || self.interrupted.contains(a))
        }) {
            self.draft = None;
        }
        self.session = Some(session);
    }

    fn add(&mut self, message: &Message) {
        let id = match message {
            Message::UserMessage(m) => &m.message_id,
            Message::AssistantMessage(m) => &m.message_id,
        };
        if !self.seen.insert(id.value.clone()) {
            if let Message::UserMessage(m) = message
                && m.interrupted == Some(true)
            {
                self.interrupt([m.message_id.value.clone()]);
            }
            return;
        }
        match message {
            Message::UserMessage(m) => {
                self.asked.push(m.message_id.value.clone());
                let body = Body::Lines(m.text.lines().map(|l| Line::raw(l.to_string())).collect());
                self.push(self.chat(Role::You, clock_of(&m.authored_at.value), body));
                self.shown_at.insert(m.message_id.value.clone(), self.entries.len() - 1);
                if m.interrupted == Some(true) {
                    self.interrupt([m.message_id.value.clone()]);
                }
            }
            Message::AssistantMessage(m) => {
                self.answered.extend(m.answers.iter().map(|a| a.value.clone()));
                let mut lines = render_markdown(&m.text);
                lines.extend(
                    m.recalled
                        .iter()
                        .map(|f| Line::styled(format!("↳ {}", f.statement), Style::new().fg(FAINT))),
                );
                let mut entry =
                    self.chat(Role::Assistant, clock_of(&m.authored_at.value), Body::Lines(lines));
                if let Entry::Chat { meta, .. } = &mut entry
                    && !m.recalled.is_empty()
                {
                    *meta = format!("{} recalled", m.recalled.len());
                }
                self.push(entry);
            }
        }
    }

    fn reply(&mut self, event: ReplyEvent, fx: &mut Vec<Effect>) {
        let Some(id) = self.session_id().filter(|id| *id == event.session_id.value) else { return };
        if !matches!(event.kind, ReplyEventKind::FAILED | ReplyEventKind::APPROVALNEEDED) {
            self.stats = Some(event.stats.clone());
        }
        let failed_ours = event.kind == ReplyEventKind::FAILED && self.draft.is_some();
        self.draft = reply::apply(self.draft.take(), &event);
        match event.kind {
            // The reply may have renamed the assistant.
            ReplyEventKind::DONE => fx.extend([Effect::Poll(id), Effect::AssistantName]),
            ReplyEventKind::FAILED if event.failure == Some(FailureReason::CANCELLED) => {
                self.interrupt(event.answers.iter().map(|a| a.value.clone()));
                self.draft =
                    self.draft.take().filter(|d| !d.answers.iter().any(|a| self.interrupted.contains(a)));
                if !self.unanswered() {
                    self.waiting_since = None;
                }
                fx.push(Effect::Poll(id));
            }
            ReplyEventKind::FAILED if failed_ours || self.waiting_since.is_some() => {
                self.waiting_since = None;
                self.failed = Some((id, event.answers.iter().map(|a| a.value.clone()).collect()));
                fx.push(Effect::ModelHealth);
                match (event.failure, &event.shortfall) {
                    (Some(FailureReason::OUTOFMEMORY), Some(shortfall)) => {
                        self.error(memory_failure_text(shortfall))
                    }
                    (Some(FailureReason::OUTOFMEMORY), None) => self.error(
                        "Not enough memory to load the model. Close other apps, /retry, or /model to switch."
                            .into(),
                    ),
                    _ => self.error("The reply failed before it was stored. /retry asks again.".into()),
                }
            }
            // The TUI has no Approval card: the PWA shows the request in full, and the reply streams here once answered.
            ReplyEventKind::APPROVALNEEDED => {
                self.waiting_since = None;
                self.error("The assistant asks for an Approval to use a Connector. Answer it in the app; the reply follows here.".into());
            }
            _ => {}
        }
    }

    fn sent(&mut self, message_id: &str, result: Result<Receipt, String>, fx: &mut Vec<Effect>) {
        let Some((index, text)) = self.sending.remove(message_id) else { return };
        let meta = match &result {
            Ok(_) => "",
            Err(_) => "not sent",
        };
        if let Some(Entry::Chat { meta: m, .. }) = self.entries.get_mut(index) {
            *m = meta.to_string();
        }
        match result {
            Ok(receipt) => {
                self.backend_error = None;
                if self.session.is_none() {
                    let opened_at = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
                    self.session = Some(Session {
                        session_id: receipt.session_id.clone(),
                        opened_at: WireInstant { value: opened_at },
                        ..Default::default()
                    });
                    fx.push(Effect::Follow(Some(receipt.session_id.value)));
                }
                fx.push(Effect::ListSessions);
            }
            Err(e) => {
                self.asked.retain(|id| id != message_id);
                if !self.unanswered() {
                    self.waiting_since = None;
                }
                self.backend_error = Some(e.clone());
                let back = self.prompt.text().is_empty();
                if back {
                    self.prompt.set(&text);
                }
                let hint = if back { " The text is back in the prompt." } else { "" };
                self.push(self.chat(
                    Role::Error,
                    self.clock.clone(),
                    Body::Lines(vec![Line::raw(format!("Not sent: {e}.{hint}"))]),
                ));
            }
        }
        if self.sending.is_empty() && std::mem::take(&mut self.cancel_after_send) && self.unanswered() {
            fx.extend(self.session_id().map(Effect::CancelReply));
        }
    }

    fn closed(&mut self, session: &Session, fx: &mut Vec<Effect>) {
        if self.session_id().as_deref() == Some(session.id()) {
            self.session = None;
            self.draft = None;
            self.waiting_since = None;
            self.group = Uuid::new_v4().to_string();
            fx.push(Effect::Follow(None));
        }
        self.info(muted(format!("Closed {}. The next Message opens a new Session.", session.label())));
        fx.push(Effect::ListSessions);
    }

    fn interrupt(&mut self, ids: impl IntoIterator<Item = String>) {
        for id in ids {
            if let Some(Entry::Chat { interrupted, .. }) =
                self.shown_at.get(&id).and_then(|at| self.entries.get_mut(*at))
            {
                *interrupted = true;
            }
            self.interrupted.insert(id);
        }
    }

    fn cancel(&mut self, fx: &mut Vec<Effect>) {
        match self.session_id().filter(|_| self.sending.is_empty()) {
            Some(id) => fx.push(Effect::CancelReply(id)),
            None => self.cancel_after_send = true,
        }
    }

    fn key(&mut self, key: KeyEvent, fx: &mut Vec<Effect>) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && key.code == KeyCode::Char('q') {
            return self.quit(fx);
        }
        if self.page.is_some() {
            return self.page_key(key);
        }
        if self.mail.is_some() {
            return self.mail_key(key, fx);
        }
        if self.picker.is_some() {
            return self.picker_key(key, fx);
        }
        if self.model_picker.is_some() {
            return self.model_picker_key(key, fx);
        }
        match key.code {
            KeyCode::Esc if self.replying() => self.cancel(fx),
            KeyCode::Char('d') if ctrl && self.prompt.text().is_empty() => self.quit(fx),
            KeyCode::Char('b') if ctrl => self.sidebar_override = Some(!self.sidebar_shown()),
            KeyCode::Char('n') if ctrl => fx.push(Effect::OpenSession { onboarding: false }),
            KeyCode::Char('o') if ctrl => self.open_picker(),
            KeyCode::Char('a') if ctrl => self.prompt.home(),
            KeyCode::Char('e') if ctrl => self.prompt.end(),
            KeyCode::Char('u') if ctrl => self.prompt.kill_to_start(),
            KeyCode::Char('k') if ctrl => self.prompt.kill_to_end(),
            KeyCode::Char('w') if ctrl => self.prompt.kill_word(),
            KeyCode::Char(c) if !ctrl => self.prompt.insert(c.encode_utf8(&mut [0; 4])),
            KeyCode::Enter => self.submit(fx),
            KeyCode::Backspace => self.prompt.backspace(),
            KeyCode::Delete => self.prompt.delete(),
            KeyCode::Left => self.prompt.left(),
            KeyCode::Right => self.prompt.right(),
            KeyCode::Home => self.prompt.home(),
            KeyCode::End => self.prompt.end(),
            KeyCode::Tab => {
                self.prompt.accept_suggestion(&COMMANDS);
            }
            KeyCode::Up if key.modifiers.contains(KeyModifiers::SHIFT) => self.scroll_back += 1,
            KeyCode::Down if key.modifiers.contains(KeyModifiers::SHIFT) => {
                self.scroll_back = self.scroll_back.saturating_sub(1)
            }
            KeyCode::Up => self.prompt.recall(-1),
            KeyCode::Down => self.prompt.recall(1),
            KeyCode::PageUp => self.scroll_back += PAGE_STEP,
            KeyCode::PageDown => self.scroll_back = self.scroll_back.saturating_sub(PAGE_STEP),
            _ => {}
        }
    }

    fn page_key(&mut self, key: KeyEvent) {
        let Some(page) = self.page.as_mut() else { return };
        let last = page.lines.len().saturating_sub(1);
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.page = None,
            KeyCode::Up => page.scroll = page.scroll.saturating_sub(1),
            KeyCode::Down => page.scroll = (page.scroll + 1).min(last),
            KeyCode::PageUp => page.scroll = page.scroll.saturating_sub(PAGE_STEP),
            KeyCode::PageDown | KeyCode::Char(' ') => page.scroll = (page.scroll + PAGE_STEP).min(last),
            KeyCode::Home => page.scroll = 0,
            KeyCode::End => page.scroll = last,
            _ => {}
        }
    }

    fn mail_opened(&mut self, listing: MailListing) {
        if !listing.configured {
            self.info(muted(
                "Gmail is not connected, and only Gmail shows here: your other mail accounts are in the Mail tab of the app. To use Gmail, turn on connectors.gmail.enabled in config.toml, run make gmail-consent, then restart the backend.",
            ));
            return;
        }
        self.mail = Some(MailBox {
            query: self.mail_query.clone(),
            items: listing.messages,
            selected: 0,
            number: String::new(),
            next: listing.next,
            capped: listing.capped,
            waiting: false,
            open: None,
            open_id: None,
        });
    }

    fn mail_more(&mut self, listing: MailListing) {
        let Some(mail) = self.mail.as_mut().filter(|mail| mail.waiting) else { return };
        mail.items.extend(listing.messages);
        mail.next = listing.next;
        mail.capped = listing.capped;
        mail.waiting = false;
    }

    fn mail_read(&mut self, message: &MailMessage, fx: &mut Vec<Effect>) {
        let Some(mail) = self.mail.as_mut().filter(|mail| mail.waiting) else { return };
        mail.waiting = false;
        mail.open = Some(Page { title: "MAIL", lines: mail_lines(message), scroll: 0 });
        mail.open_id = Some(message.id.clone());
        fx.push(Effect::MailAssist(message.id.clone()));
    }

    /// Puts the stored summary, verdict and draft between the headers and the body of the open mail.
    fn mail_assist(&mut self, id: &str, result: Result<MailAssist, String>) {
        let Some(mail) = self.mail.as_mut().filter(|mail| mail.open_id.as_deref() == Some(id)) else {
            return;
        };
        let Some(page) = mail.open.as_mut() else { return };
        let lines = match result {
            Ok(assist) => assist_lines(&assist),
            Err(e) => muted(format!("Mail assist could not be read: {e}")),
        };
        let at = MAIL_HEADER_LINES.min(page.lines.len());
        let rule = Line::styled("─".repeat(40), Style::new().fg(RULE));
        page.lines.splice(at..at, lines.into_iter().chain([rule]));
    }

    fn mail_key(&mut self, key: KeyEvent, fx: &mut Vec<Effect>) {
        let Some(mail) = self.mail.as_mut() else { return };
        if let Some(page) = mail.open.as_mut() {
            let last = page.lines.len().saturating_sub(1);
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => {
                    mail.open = None;
                    mail.open_id = None;
                }
                KeyCode::Char('d') => fx.extend(mail.open_id.clone().map(Effect::DiscussMail)),
                KeyCode::Up => page.scroll = page.scroll.saturating_sub(1),
                KeyCode::Down => page.scroll = (page.scroll + 1).min(last),
                KeyCode::PageUp => page.scroll = page.scroll.saturating_sub(PAGE_STEP),
                KeyCode::PageDown | KeyCode::Char(' ') => page.scroll = (page.scroll + PAGE_STEP).min(last),
                KeyCode::Home => page.scroll = 0,
                KeyCode::End => page.scroll = last,
                _ => {}
            }
            return;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.mail = None,
            KeyCode::Up => {
                mail.number.clear();
                mail.selected = mail.selected.saturating_sub(1);
            }
            KeyCode::Down => {
                mail.number.clear();
                let last = mail.items.len().saturating_sub(1);
                if mail.selected >= last
                    && let (Some(after), false) = (mail.next.clone(), mail.waiting)
                {
                    mail.waiting = true;
                    fx.push(Effect::Mail { query: mail.query.clone(), after: Some(after), more: true });
                }
                mail.selected = (mail.selected + 1).min(last);
            }
            KeyCode::PageUp => mail.selected = mail.selected.saturating_sub(PAGE_STEP),
            KeyCode::PageDown => {
                mail.selected = (mail.selected + PAGE_STEP).min(mail.items.len().saturating_sub(1))
            }
            KeyCode::Char(c) if c.is_ascii_digit() && mail.number.len() < 3 => mail.number.push(c),
            KeyCode::Backspace => {
                mail.number.pop();
            }
            KeyCode::Enter => {
                if let Some(row) =
                    mail.number.parse::<usize>().ok().filter(|n| (1..=mail.items.len()).contains(n))
                {
                    mail.selected = row - 1;
                }
                mail.number.clear();
                if let (Some(item), false) = (mail.items.get(mail.selected), mail.waiting) {
                    mail.waiting = true;
                    fx.push(Effect::MailRead(item.id.clone()));
                }
            }
            _ => {}
        }
    }

    fn open_picker(&mut self) {
        let items = session_list(&self.sessions, self.session.as_ref());
        if items.is_empty() {
            self.toast = Some(("No open Sessions yet".into(), self.now + TOAST_FOR));
            return;
        }
        let current = self.session_id();
        let selected = items.iter().position(|(id, _)| id.is_none() || *id == current).unwrap_or(0);
        self.picker = Some(Picker { items, current, selected });
    }

    fn picker_key(&mut self, key: KeyEvent, fx: &mut Vec<Effect>) {
        let Some(picker) = self.picker.as_mut() else { return };
        match key.code {
            KeyCode::Esc => self.picker = None,
            KeyCode::Up => picker.selected = picker.selected.saturating_sub(1),
            KeyCode::Down => picker.selected = (picker.selected + 1).min(picker.items.len() - 1),
            KeyCode::Enter => {
                let chosen = picker.items[picker.selected].0.clone();
                let current = picker.current.clone();
                self.picker = None;
                if let Some(id) = chosen.filter(|id| Some(id) != current.as_ref()) {
                    fx.push(Effect::LoadSession(id));
                }
            }
            _ => {}
        }
    }

    fn open_model_picker(&mut self, list: ModelList) {
        if list.available.is_empty() {
            self.toast = Some(("No models available".into(), self.now + TOAST_FOR));
            return;
        }
        let current = list.current.clone();
        let selected = list.available.iter().position(|n| Some(n) == current.as_ref()).unwrap_or(0);
        self.model_picker = Some(ModelPicker { items: list.available, current, selected });
    }

    fn model_picker_key(&mut self, key: KeyEvent, fx: &mut Vec<Effect>) {
        let Some(picker) = self.model_picker.as_mut() else { return };
        match key.code {
            KeyCode::Esc => self.model_picker = None,
            KeyCode::Up => picker.selected = picker.selected.saturating_sub(1),
            KeyCode::Down => picker.selected = (picker.selected + 1).min(picker.items.len() - 1),
            KeyCode::Enter => {
                let name = picker.items[picker.selected].clone();
                let current = picker.current.clone();
                self.model_picker = None;
                if Some(&name) != current.as_ref() {
                    fx.push(Effect::SwitchModel(name));
                }
            }
            _ => {}
        }
    }

    fn quit(&mut self, fx: &mut Vec<Effect>) {
        self.quit = true;
        fx.push(Effect::Quit);
    }

    fn submit(&mut self, fx: &mut Vec<Effect>) {
        let text = self.prompt.submit();
        if text.is_empty() {
            return;
        }
        if text.starts_with('/') {
            self.command(&text, fx);
        } else {
            self.send(text, fx);
        }
    }

    fn send(&mut self, text: String, fx: &mut Vec<Effect>) {
        let message_id = Uuid::new_v4().to_string();
        self.scroll_back = 0;
        self.seen.insert(message_id.clone());
        self.asked.push(message_id.clone());
        self.waiting_since.get_or_insert(self.now);
        let body = Body::Lines(text.lines().map(|l| Line::raw(l.to_string())).collect());
        let mut entry = self.chat(Role::You, self.clock.clone(), body);
        if let Entry::Chat { meta, .. } = &mut entry {
            *meta = "sending".into();
        }
        self.push(entry);
        self.sending.insert(message_id.clone(), (self.entries.len() - 1, text.clone()));
        self.shown_at.insert(message_id.clone(), self.entries.len() - 1);
        let (session_id, client_group_ref) = match self.session_id() {
            Some(id) => (Some(id), None),
            None => (None, Some(self.group.clone())),
        };
        fx.push(Effect::Send(SendMessages {
            session_id: session_id.map(|value| WireSessionId { value }),
            client_group_ref: client_group_ref.map(|value| ClientGroupRef { value }),
            messages: vec![UserMessageInput {
                message_id: WireMessageId { value: message_id },
                authored_at: WireInstant { value: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true) },
                text,
                mode: None,
                attachments: None,
            }],
        }));
    }

    fn command(&mut self, text: &str, fx: &mut Vec<Effect>) {
        match text.split_whitespace().next().unwrap_or_default() {
            "/quit" | "/exit" => self.quit(fx),
            "/help" => self.info(help()),
            "/new" => fx.push(Effect::OpenSession { onboarding: false }),
            "/onboarding" => fx.push(Effect::OpenSession { onboarding: true }),
            "/sessions" => self.open_picker(),
            "/close" => match self.session_id() {
                Some(id) => fx.push(Effect::Close(id)),
                None => self.info(muted("No Session is open. The next Message opens one.")),
            },
            "/notebook" => fx.push(Effect::Notebook),
            "/audit" => fx.push(Effect::Audit),
            "/retry" => self.retry(fx),
            "/agenda" => fx.push(Effect::Agenda),
            "/mail" => {
                let query = text.trim_start_matches("/mail").trim().to_string();
                self.mail_query = query.clone();
                fx.push(Effect::Mail { query, after: None, more: false });
            }
            "/name" => match text.trim_start_matches("/name").trim() {
                "" => self.info(muted(format!("Name: {}. /name <new name> renames.", self.assistant_name))),
                name => fx.push(Effect::RenameAssistant(name.to_string())),
            },
            "/model" => match text.split_whitespace().nth(1) {
                Some(name) => fx.push(Effect::SwitchModel(name.to_string())),
                None => fx.push(Effect::ListModels),
            },
            c => self.info(muted(format!("Unknown command: {c}. Type /help."))),
        }
    }

    fn retry(&mut self, fx: &mut Vec<Effect>) {
        match self.failed.take() {
            Some((session_id, answers)) if self.session_id().as_deref() == Some(session_id.as_str()) => {
                self.waiting_since = Some(self.now);
                fx.push(Effect::Retry { session_id, answers });
            }
            _ => self.info(muted("No failed reply in this Session to retry.")),
        }
    }

    fn chat(&self, role: Role, when: String, body: Body) -> Entry {
        let label = match role {
            Role::You => "you",
            Role::Assistant => &self.assistant_name,
            Role::Error => "error",
            Role::Info => "",
        };
        Entry::Chat { role, label: label.into(), when, body, meta: String::new(), interrupted: false }
    }

    fn error(&mut self, text: String) {
        self.push(self.chat(Role::Error, self.clock.clone(), Body::Lines(vec![Line::raw(text)])));
    }

    fn info(&mut self, lines: Vec<Line<'static>>) {
        self.push(self.chat(Role::Info, self.clock.clone(), Body::Lines(lines)));
    }

    fn push(&mut self, entry: Entry) {
        self.entries.push(entry);
    }
}

/// What a reply refused for memory says (ADR 0052): what did not fit, and what to do about it.
fn memory_failure_text(shortfall: &MemoryShortfall) -> String {
    let sizes = match (shortfall.model_gb, shortfall.ceiling_gb) {
        (Some(need), Some(free)) => format!(": needs {need:.1} GB, {free:.1} GB free"),
        (Some(need), None) => format!(": needs {need:.1} GB"),
        (None, Some(free)) => format!(": {free:.1} GB free"),
        (None, None) => String::new(),
    };
    let switch = match (shortfall.fits.first(), shortfall.size_unknown.first()) {
        (Some(fits), _) => format!(", or /model {fits}"),
        (None, Some(maybe)) => format!(", or /model {maybe} (size unknown)"),
        (None, None) => String::new(),
    };
    let then = if switch.is_empty() { " or /retry" } else { ", /retry" };
    format!("Not enough memory for {}{sizes}. Close other apps{then}{switch}.", shortfall.model)
}

fn friendly_model_error(err: &str) -> String {
    if err.starts_with("model-not-served") {
        "The model server serves no model by that name.".into()
    } else if err.starts_with("model-fixed") {
        "The model server serves only the model it started with.".into()
    } else {
        "The model server did not answer.".into()
    }
}

fn agenda_lines(calendar: &Calendar) -> Vec<Line<'static>> {
    if let Some(notice) = agenda_notice(Some(calendar)) {
        return muted(notice);
    }
    calendar
        .events
        .iter()
        .flatten()
        .map(|event| {
            Line::from(vec![
                Span::styled(format!("{} ", agenda_start(event)), Style::new().fg(MUTED)),
                Span::styled(event.title.clone(), Style::new().fg(FAIENCE)),
            ])
        })
        .collect()
}

fn audit_lines(pages: &[AuditPage]) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    for page in pages {
        if !out.is_empty() {
            out.push(Line::raw(""));
        }
        out.push(Line::styled(page.title.clone(), Style::new().fg(GOLD).add_modifier(Modifier::BOLD)));
        out.push(Line::styled(page.path.clone(), Style::new().fg(FAINT)));
        out.extend(render_markdown(&page.markdown));
    }
    if out.is_empty() {
        out = muted("(the Audit Export is empty)");
    }
    out
}

/// `Anna de Vries <anna@example.com>` as `Anna de Vries`; a bare address stays as it is.
pub fn mail_sender(from: &str) -> String {
    let from = from.trim();
    match from.split_once('<') {
        Some((name, _)) if !name.trim().trim_matches('"').is_empty() => {
            name.trim().trim_matches('"').to_string()
        }
        Some((_, address)) => address.trim_end_matches('>').trim().to_string(),
        None => from.to_string(),
    }
}

/// A Date header as `10 Nov 09:12`, in the offset the header carries; one that does not parse is shown as it came.
pub fn mail_date(date: &str) -> String {
    chrono::DateTime::parse_from_rfc2822(date.trim())
        .map(|d| d.format("%d %b %H:%M").to_string())
        .unwrap_or_else(|_| date.to_string())
}

pub const MAIL_FROM: usize = 22;
pub const MAIL_SUBJECT: usize = 44;

/// One row of the mail list: its number, sender, subject and date. The selection is styled by the view.
pub fn mail_row(number: usize, item: &MailSummary) -> String {
    let subject = if item.subject.trim().is_empty() { "(no subject)" } else { item.subject.trim() };
    format!(
        "{number:>3}  {:<from$}  {:<subject_width$}  {}",
        ellipsize(&mail_sender(&item.from), MAIL_FROM),
        ellipsize(subject, MAIL_SUBJECT),
        mail_date(&item.date),
        from = MAIL_FROM,
        subject_width = MAIL_SUBJECT,
    )
}

/// The subject, From, To, Date and the rule under them: what `mail_lines` puts above the body.
const MAIL_HEADER_LINES: usize = 5;

/// The verdict in words: the warning headings with the reason when a flag applies, and the sender check. Never "safe".
pub fn verdict_lines(verdict: &MailVerdict) -> Vec<Line<'static>> {
    let headings: Vec<&str> = [
        (verdict.spam_or_phishing, "Possible phishing"),
        (verdict.assistant_instructions, "Contains instructions for the assistant"),
        (verdict.auth == MailAuth::Fail, "Sender check failed"),
    ]
    .into_iter()
    .filter_map(|(on, heading)| on.then_some(heading))
    .collect();
    let domain = verdict.auth_domain.as_ref().map(|d| format!(" ({d})")).unwrap_or_default();
    let check = Line::styled(format!("Sender check: DMARC {}{domain}", verdict.auth), Style::new().fg(MUTED));
    if headings.is_empty() {
        return vec![check];
    }
    let mut out =
        vec![Line::styled(headings.join(" · "), Style::new().fg(CARNELIAN).add_modifier(Modifier::BOLD))];
    // The reason explains the model's flags. With only a failed sender check it is the model's all-clear.
    if verdict.spam_or_phishing || verdict.assistant_instructions {
        out.push(Line::raw(verdict.reason.clone()));
    }
    out.push(check);
    out
}

fn assist_lines(assist: &MailAssist) -> Vec<Line<'static>> {
    let mut out = match &assist.summary {
        Some(summary) => summary.lines().map(|line| Line::raw(line.to_string())).collect(),
        None => muted("No summary yet"),
    };
    out.extend(assist.verdict.as_ref().map(verdict_lines).unwrap_or_default());
    if let Some(draft) = &assist.draft {
        let day = DateTime::parse_from_rfc3339(&draft.kept_until.value)
            .map(|t| t.with_timezone(&Local).format("%-d %b %Y").to_string())
            .unwrap_or_else(|_| draft.kept_until.value.clone());
        out.push(Line::styled(format!("Saved draft · Kept until {day}"), Style::new().fg(GOLD_DIM)));
        out.extend(draft.body.lines().map(|line| Line::raw(line.to_string())));
    }
    out
}

fn mail_lines(message: &MailMessage) -> Vec<Line<'static>> {
    let header = |name: &str, value: &str| {
        Line::from(vec![
            Span::styled(format!("{name:<8}"), Style::new().fg(GOLD_DIM)),
            Span::raw(value.to_string()),
        ])
    };
    let subject = if message.subject.trim().is_empty() { "(no subject)" } else { message.subject.trim() };
    let mut out = vec![
        Line::styled(subject.to_string(), Style::new().fg(GOLD).add_modifier(Modifier::BOLD)),
        header("From", &message.from),
        header("To", &message.to),
        header("Date", &mail_date(&message.date)),
        Line::styled("─".repeat(40), Style::new().fg(RULE)),
    ];
    out.extend(message.body.replace("\r\n", "\n").lines().map(|line| Line::raw(line.to_string())));
    if message.truncated {
        out.push(Line::raw(""));
        out.push(Line::styled("(the mail is longer than this; the rest is cut off)", Style::new().fg(MUTED)));
    }
    out
}

fn masthead(base_url: &str) -> Vec<Line<'static>> {
    vec![
        Line::styled("◇────────────◇", Style::new().fg(GOLD_DIM)),
        Line::from(vec![Span::styled(
            "p e r s o n a l   a s s i s t a n t",
            Style::new().fg(GOLD).add_modifier(Modifier::BOLD),
        )]),
        Line::raw(""),
        Line::from(vec![
            Span::styled("· ", Style::new().fg(RULE)),
            Span::styled(format!("{:<8}", "backend"), Style::new().fg(GOLD_DIM)),
            Span::styled(base_url.to_string(), Style::new().fg(MUTED)),
        ]),
        Line::raw(""),
        Line::from(vec![
            Span::styled("type ", Style::new().fg(MUTED)),
            Span::styled("/help", Style::new().fg(GOLD)),
            Span::styled(" for commands and keys", Style::new().fg(MUTED)),
        ]),
    ]
}

fn help() -> Vec<Line<'static>> {
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let row = |(k, d): &(&str, &str)| {
        Line::from(vec![
            Span::styled(format!("  {k:<12}"), Style::new().fg(GOLD)),
            Span::raw(format!(" {d}")),
        ])
    };
    let mut out = vec![Line::styled("Commands", bold)];
    out.extend(HELP_LINES.iter().map(row));
    out.push(Line::raw(""));
    out.push(Line::styled("Keys", bold));
    out.extend(KEY_LINES.iter().map(row));
    out.push(Line::raw(""));
    out.push(Line::styled("Anything else is a Message.", Style::new().fg(MUTED)));
    out
}

pub fn role_color(role: Role) -> Option<Color> {
    match role {
        Role::You => Some(LAPIS),
        Role::Assistant => Some(GOLD),
        Role::Error => Some(CARNELIAN),
        Role::Info => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{
        AssistantMessage, AssistantRole, Instant as Stamp, MessageId, RecalledFact, SessionId, UserMessage,
        UserRole, parse_reply_event,
    };

    pub(crate) fn app() -> App {
        App::new("http://127.0.0.1:8080", Instant::now(), "09:30".into())
    }

    fn key(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn ctrl(c: char) -> Event {
        Event::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL))
    }

    pub(crate) fn type_line(app: &mut App, text: &str) -> Vec<Effect> {
        app.handle(Event::Paste(text.into()));
        app.handle(key(KeyCode::Enter))
    }

    fn last_text(app: &App) -> String {
        match app.entries.last().unwrap() {
            Entry::Chat { body: Body::Lines(lines), .. } => {
                lines.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
            }
            Entry::Chat { body: Body::Streaming(s), .. } => s.clone(),
            other => format!("{other:?}"),
        }
    }

    fn user(id: &str, text: &str) -> Message {
        Message::UserMessage(UserMessage {
            role: UserRole::USER,
            message_id: MessageId { value: id.into() },
            authored_at: Stamp { value: "2026-10-25T09:00:00Z".into() },
            text: text.into(),
            mode: None,
            attachments: None,
            interrupted: None,
        })
    }

    fn assistant(id: &str, text: &str, answers: &[&str], recalled: Vec<RecalledFact>) -> Message {
        Message::AssistantMessage(AssistantMessage {
            role: AssistantRole::ASSISTANT,
            message_id: MessageId { value: id.into() },
            authored_at: Stamp { value: "2026-10-25T09:00:00Z".into() },
            text: text.into(),
            answers: answers.iter().map(|a| MessageId { value: a.to_string() }).collect(),
            recalled,
            links: Vec::new(),
        })
    }

    fn session(id: &str, messages: Vec<Message>) -> Session {
        Session {
            session_id: SessionId { value: id.into() },
            opened_at: Stamp { value: "2026-10-25T09:00:00Z".into() },
            messages,
            ..Default::default()
        }
    }

    fn summary(id: &str, title: &str, closed: bool) -> SessionSummary {
        SessionSummary {
            session_id: SessionId { value: id.into() },
            opened_at: Stamp { value: "2026-10-25T09:00:00Z".into() },
            closed_at: closed.then(|| Stamp { value: "2026-10-25T10:00:00Z".into() }),
            title: Some(title.into()),
            ..Default::default()
        }
    }

    fn reply(kind: ReplyEventKind, session: &str, answers: &[String], text: &str) -> Event {
        Event::Reply(ReplyEvent {
            kind,
            session_id: SessionId { value: session.into() },
            answers: answers.iter().map(|a| MessageId { value: a.clone() }).collect(),
            text: text.into(),
            stats: ReplyStats {
                prompt_tokens: 800,
                completion_tokens: 3,
                window: 16000,
                tokens_per_second: 20.0,
            },
            ..Default::default()
        })
    }

    fn sent_id(fx: &[Effect]) -> String {
        match fx {
            [Effect::Send(batch)] => batch.messages[0].message_id.value.clone(),
            other => panic!("{other:?}"),
        }
    }

    fn opened(app: &mut App, id: &str) {
        app.handle(Event::Shown(Ok(session(id, vec![]))));
    }

    #[test]
    fn the_client_opens_a_session_asks_after_the_model_and_reads_the_calendar_and_the_name_on_start() {
        assert_eq!(
            app().start(),
            vec![
                Effect::OpenSession { onboarding: false },
                Effect::ModelHealth,
                Effect::Calendar,
                Effect::AssistantName
            ]
        );
        assert_eq!(app().handle(Event::RefreshDue), vec![Effect::ListSessions, Effect::Calendar]);
    }

    fn calendar(events: &[(&str, &str, bool)]) -> Calendar {
        Calendar {
            configured: true,
            events: Some(
                events
                    .iter()
                    .map(|(title, start, all_day)| CalendarEvent {
                        title: title.to_string(),
                        start: Stamp { value: start.to_string() },
                        all_day: *all_day,
                        ..Default::default()
                    })
                    .collect(),
            ),
        }
    }

    #[test]
    fn the_agenda_lists_every_event_and_says_why_there_is_none() {
        let mut app = app();
        assert_eq!(type_line(&mut app, "/agenda"), vec![Effect::Agenda]);
        app.handle(Event::Agenda(Ok(Calendar { configured: false, events: None })));
        assert_eq!(last_text(&app), "(not configured)");
        app.handle(Event::Agenda(Ok(Calendar { configured: true, events: None })));
        assert_eq!(last_text(&app), "(not read yet)");
        app.handle(Event::Agenda(Ok(calendar(&[]))));
        assert_eq!(last_text(&app), "(nothing planned)");
        app.handle(Event::Agenda(Ok(calendar(&[
            ("Standup", "2026-10-26T09:30:00+01:00", false),
            ("Day off", "2026-10-29T00:00:00+01:00", true),
        ]))));
        assert_eq!(last_text(&app), "10-26 09:30   Standup\n10-29 all day Day off");
        assert!(app.calendar.is_some());
    }

    #[test]
    fn a_shown_session_lists_its_messages_and_follows_its_replies() {
        let mut app = app();
        let recalled = vec![RecalledFact {
            valid_from: Stamp { value: "x".into() },
            statement: "I live in Utrecht".into(),
        }];
        let s = session(
            "s-1",
            vec![user("m1", "I bike to work"), assistant("m2", "**Every** day?", &["m1"], recalled)],
        );
        let fx = app.handle(Event::Shown(Ok(s)));
        assert_eq!(fx, vec![Effect::Follow(Some("s-1".into())), Effect::ListSessions]);
        assert_eq!(last_text(&app), "Every day?\n↳ I live in Utrecht");
        assert!(
            matches!(app.entries.last(), Some(Entry::Chat { role: Role::Assistant, meta, .. }) if meta == "1 recalled")
        );
        assert_eq!(app.status(), (Status::Idle, "ready"));
    }

    #[test]
    fn a_message_goes_to_the_session_on_screen() {
        let mut app = app();
        opened(&mut app, "s-1");
        let fx = type_line(&mut app, "hello");
        let [Effect::Send(batch)] = fx.as_slice() else { panic!("{fx:?}") };
        assert_eq!(
            (batch.session_id.as_ref().map(|s| s.value.as_str()), batch.client_group_ref.as_ref()),
            (Some("s-1"), None)
        );
        assert_eq!(batch.messages[0].text, "hello");
        assert_eq!(batch.messages[0].message_id.value.len(), 36);
        assert!(batch.messages[0].authored_at.value.ends_with('Z'));
        assert_eq!(app.status(), (Status::Working, "waiting for the reply"));
        assert!(
            matches!(app.entries.last(), Some(Entry::Chat { role: Role::You, meta, .. }) if meta == "sending")
        );
    }

    #[test]
    fn a_streamed_reply_gives_way_to_the_stored_one_without_a_duplicate() {
        let mut app = app();
        opened(&mut app, "s-1");
        let id = sent_id(&type_line(&mut app, "hello"));
        app.handle(Event::Sent {
            message_id: id.clone(),
            result: Ok(Receipt {
                session_id: SessionId { value: "s-1".into() },
                accepted: vec![MessageId { value: id.clone() }],
            }),
        });
        let ids = vec![id.clone()];
        app.handle(reply(ReplyEventKind::DELTA, "s-1", &ids, "**Hel"));
        app.handle(reply(ReplyEventKind::DELTA, "s-1", &ids, "lo**"));
        assert!(
            matches!(app.draft_entry(), Some(Entry::Chat { body: Body::Streaming(t), .. }) if t == "**Hello**")
        );
        assert!(
            app.handle(reply(ReplyEventKind::DELTA, "other", &ids, "x")).is_empty(),
            "another Session's reply"
        );
        assert_eq!(
            app.handle(reply(ReplyEventKind::DONE, "s-1", &ids, "**Hello**")),
            vec![Effect::Poll("s-1".into()), Effect::AssistantName]
        );
        assert!(app.draft_entry().is_some(), "still on screen until the stored reply is");
        let before = app.entries.len();
        let stored =
            session("s-1", vec![user(&id, "hello"), assistant("r1", "**Hello**", &[&id], Vec::new())]);
        app.handle(Event::Polled(Ok(stored)));
        assert_eq!(app.entries.len(), before + 1, "the user's own Message is not listed twice");
        assert_eq!(last_text(&app), "Hello");
        assert!(app.draft_entry().is_none() && app.draft.is_none());
        assert_eq!(app.status(), (Status::Idle, "ready"));
        assert_eq!(app.stats.unwrap().window, 16000);
    }

    #[test]
    fn polling_runs_only_while_a_message_waits_for_its_reply() {
        let mut app = app();
        opened(&mut app, "s-1");
        assert!(app.handle(Event::PollDue).is_empty());
        type_line(&mut app, "hello");
        assert_eq!(app.handle(Event::PollDue), vec![Effect::Poll("s-1".into())]);
    }

    #[test]
    fn a_failed_reply_is_said_and_voids_the_draft() {
        let mut app = app();
        opened(&mut app, "s-1");
        let ids = vec![sent_id(&type_line(&mut app, "hello"))];
        app.handle(reply(ReplyEventKind::DELTA, "s-1", &ids, "half"));
        app.handle(reply(ReplyEventKind::FAILED, "s-1", &ids, ""));
        assert!(app.draft.is_none());
        assert_eq!(last_text(&app), "The reply failed before it was stored. /retry asks again.");
        assert_eq!(app.status().0, Status::Idle);
    }

    #[test]
    fn a_reply_that_waits_for_an_approval_says_where_to_answer_it() {
        let mut app = app();
        opened(&mut app, "s-1");
        let ids = vec![sent_id(&type_line(&mut app, "find the invoice"))];
        app.handle(reply(ReplyEventKind::DELTA, "s-1", &ids, "Let me"));
        app.handle(reply(ReplyEventKind::APPROVALNEEDED, "s-1", &ids, ""));
        assert!(app.draft.is_none());
        assert!(last_text(&app).starts_with("The assistant asks for an Approval"));
        assert_eq!(app.status().0, Status::Idle);
    }

    fn cancelled(session: &str, answers: &[String]) -> Event {
        let Event::Reply(event) = reply(ReplyEventKind::FAILED, session, answers, "") else { unreachable!() };
        Event::Reply(ReplyEvent { failure: Some(FailureReason::CANCELLED), ..event })
    }

    fn stored(app: &mut App, session: &str, id: &str) -> Vec<Effect> {
        app.handle(Event::Sent {
            message_id: id.into(),
            result: Ok(Receipt {
                session_id: SessionId { value: session.into() },
                accepted: vec![MessageId { value: id.into() }],
            }),
        })
    }

    fn interrupted(app: &App) -> Vec<String> {
        app.entries
            .iter()
            .filter_map(|e| match e {
                Entry::Chat { interrupted: true, body: Body::Lines(lines), .. } => Some(lines[0].to_string()),
                _ => None,
            })
            .collect()
    }

    fn stopped(id: &str, text: &str) -> Message {
        let Message::UserMessage(m) = user(id, text) else { unreachable!() };
        Message::UserMessage(UserMessage { interrupted: Some(true), ..m })
    }

    #[test]
    fn a_cancelled_reply_voids_the_draft_stops_waiting_and_says_interrupted() {
        let mut app = app();
        opened(&mut app, "s-1");
        let ids = vec![sent_id(&type_line(&mut app, "hello"))];
        app.handle(reply(ReplyEventKind::DELTA, "s-1", &ids, "half"));
        assert_eq!(app.handle(cancelled("s-1", &ids)), vec![Effect::Poll("s-1".into())]);
        assert!(app.draft.is_none() && !app.replying());
        assert_eq!(interrupted(&app), vec!["hello"]);
        assert_eq!(app.status(), (Status::Idle, "ready"));
        assert!(app.handle(Event::PollDue).is_empty(), "no reply is awaited");
    }

    #[test]
    fn esc_while_a_reply_runs_asks_to_cancel_it_and_the_interruption_shows_once() {
        let mut app = app();
        opened(&mut app, "s-1");
        let ids = vec![sent_id(&type_line(&mut app, "hello"))];
        stored(&mut app, "s-1", &ids[0]);
        app.handle(reply(ReplyEventKind::DELTA, "s-1", &ids, "half"));
        assert_eq!(app.handle(key(KeyCode::Esc)), vec![Effect::CancelReply("s-1".into())]);
        assert!(app.picker.is_none() && app.page.is_none());
        app.handle(Event::Cancelled(Ok(())));
        app.handle(reply(ReplyEventKind::DELTA, "s-1", &ids, " more"));
        app.handle(cancelled("s-1", &ids));
        app.handle(Event::Polled(Ok(session("s-1", vec![stopped(&ids[0], "hello")]))));
        assert_eq!(interrupted(&app), vec!["hello"]);
        assert!(app.draft_entry().is_none());
        assert!(app.handle(key(KeyCode::Esc)).is_empty(), "nothing left to interrupt");
    }

    #[test]
    fn an_interruption_the_stream_missed_arrives_with_the_poll() {
        let mut app = app();
        opened(&mut app, "s-1");
        let id = sent_id(&type_line(&mut app, "hello"));
        stored(&mut app, "s-1", &id);
        app.handle(key(KeyCode::Esc));
        app.handle(Event::Polled(Ok(session("s-1", vec![stopped(&id, "hello")]))));
        assert_eq!(interrupted(&app), vec!["hello"]);
        assert_eq!(app.status(), (Status::Idle, "ready"));
    }

    #[test]
    fn esc_before_the_message_is_stored_cancels_once_it_is() {
        let mut app = app();
        let id = sent_id(&type_line(&mut app, "hello"));
        assert!(app.handle(key(KeyCode::Esc)).is_empty());
        assert_eq!(
            stored(&mut app, "s-new", &id),
            vec![
                Effect::Follow(Some("s-new".into())),
                Effect::ListSessions,
                Effect::CancelReply("s-new".into())
            ]
        );
        assert!(stored(&mut app, "s-new", &id).is_empty(), "the cancel is asked for once");
    }

    #[test]
    fn esc_with_no_reply_running_keeps_its_meaning() {
        let mut app = app();
        opened(&mut app, "s-1");
        assert!(app.handle(key(KeyCode::Esc)).is_empty());
        type_line(&mut app, "hello");
        app.handle(Event::Notebook(Ok("# Notebook".into())));
        assert!(app.handle(key(KeyCode::Esc)).is_empty(), "the page closes; the reply runs on");
        assert!(app.page.is_none() && app.replying());
    }

    #[test]
    fn an_interrupt_that_fails_says_so_in_a_toast_and_the_reply_is_still_awaited() {
        let mut app = app();
        opened(&mut app, "s-1");
        type_line(&mut app, "hello");
        let before = app.entries.len();
        app.handle(key(KeyCode::Esc));
        app.handle(Event::Cancelled(Err("the backend at x does not answer".into())));
        assert!(app.toast.as_ref().unwrap().0.starts_with("Could not interrupt"));
        assert_eq!(app.entries.len(), before);
        assert!(interrupted(&app).is_empty() && app.replying());
    }

    #[test]
    fn a_loaded_session_shows_interrupted_under_each_message_whose_reply_stopped() {
        let mut app = app();
        let messages = vec![
            stopped("m1", "one"),
            user("m2", "two"),
            assistant("r", "Two.", &["m2"], Vec::new()),
            stopped("m3", "three"),
        ];
        app.handle(Event::Shown(Ok(session("s-1", messages))));
        assert_eq!(interrupted(&app), vec!["one", "three"]);
        assert_eq!(app.status(), (Status::Idle, "ready"));
    }

    #[test]
    fn a_frame_the_client_cannot_read_leaves_the_draft_and_the_stored_reply_still_arrives() {
        let mut app = app();
        opened(&mut app, "s-1");
        let id = sent_id(&type_line(&mut app, "hello"));
        app.handle(reply(ReplyEventKind::DELTA, "s-1", std::slice::from_ref(&id), "Hel"));
        let unknown = format!(
            r#"{{"kind": "PAUSED", "sessionId": "s-1", "answers": ["{id}"], "text": "",
                "stats": {{"promptTokens": 0, "completionTokens": 0, "window": 0, "tokensPerSecond": 0.0}}}}"#
        );
        assert!(parse_reply_event(&unknown).is_none());

        assert_eq!(app.draft.as_ref().map(|d| d.text.as_str()), Some("Hel"));
        assert_eq!(app.handle(Event::PollDue), vec![Effect::Poll("s-1".into())]);
        let stored = session("s-1", vec![user(&id, "hello"), assistant("r1", "Hello", &[&id], Vec::new())]);
        app.handle(Event::Polled(Ok(stored)));
        assert_eq!(last_text(&app), "Hello");
        assert!(app.draft.is_none());
    }

    #[test]
    fn a_reconnect_drops_the_draft_and_polls() {
        let mut app = app();
        opened(&mut app, "s-1");
        app.handle(reply(ReplyEventKind::DELTA, "s-1", &["m".into()], "half"));
        assert_eq!(app.handle(Event::StreamUp), vec![Effect::Poll("s-1".into())]);
        assert!(app.draft.is_none() && app.stream_live);
    }

    #[test]
    fn a_message_that_was_not_sent_comes_back_to_the_prompt() {
        let mut app = app();
        opened(&mut app, "s-1");
        let id = sent_id(&type_line(&mut app, "hello"));
        app.handle(Event::Sent { message_id: id, result: Err("the backend at x does not answer".into()) });
        assert_eq!(app.prompt.text(), "hello");
        assert_eq!(
            last_text(&app),
            "Not sent: the backend at x does not answer. The text is back in the prompt."
        );
        assert_eq!(app.status(), (Status::Error, "backend error"));
        assert!(app.handle(Event::PollDue).is_empty());
    }

    #[test]
    fn after_close_the_next_message_opens_a_new_session() {
        let mut app = app();
        opened(&mut app, "s-1");
        assert_eq!(type_line(&mut app, "/close"), vec![Effect::Close("s-1".into())]);
        let fx = app
            .handle(Event::Closed(Ok(Session { title: Some("Pay rise".into()), ..session("s-1", vec![]) })));
        assert_eq!(fx, vec![Effect::Follow(None), Effect::ListSessions]);
        assert_eq!(last_text(&app), "Closed Pay rise. The next Message opens a new Session.");
        let fx = type_line(&mut app, "again");
        let [Effect::Send(batch)] = fx.as_slice() else { panic!("{fx:?}") };
        assert!(batch.session_id.is_none() && batch.client_group_ref.is_some());
        let id = batch.messages[0].message_id.value.clone();
        let fx = app.handle(Event::Sent {
            message_id: id.clone(),
            result: Ok(Receipt {
                session_id: SessionId { value: "s-2".into() },
                accepted: vec![MessageId { value: id }],
            }),
        });
        assert_eq!(fx, vec![Effect::Follow(Some("s-2".into())), Effect::ListSessions]);
        assert_eq!(app.session_id().as_deref(), Some("s-2"));
        assert!(type_line(&mut app, "/close").contains(&Effect::Close("s-2".into())));
    }

    #[test]
    fn the_session_list_returns_to_another_open_session() {
        let mut app = app();
        opened(&mut app, "s-new");
        app.handle(Event::Sessions(Ok(vec![
            summary("s-2", "Pay rise", false),
            summary("s-1", "Move", true),
        ])));
        assert_eq!(app.handle(ctrl('o')), vec![]);
        let picker = app.picker.as_ref().unwrap();
        assert_eq!(picker.items, vec![(None, "New Session".into()), (Some("s-2".into()), "Pay rise".into())]);
        assert_eq!(picker.selected, 0);
        app.handle(key(KeyCode::Down));
        assert_eq!(app.handle(key(KeyCode::Enter)), vec![Effect::LoadSession("s-2".into())]);
        assert!(app.picker.is_none());
    }

    #[test]
    fn picking_the_session_on_screen_or_esc_loads_nothing() {
        let mut app = app();
        opened(&mut app, "s-1");
        app.handle(Event::Sessions(Ok(vec![summary("s-1", "Move", false)])));
        app.handle(ctrl('o'));
        assert!(app.handle(key(KeyCode::Enter)).is_empty());
        app.handle(ctrl('o'));
        assert!(app.handle(key(KeyCode::Esc)).is_empty());
        assert!(app.picker.is_none());
    }

    #[test]
    fn returning_to_a_session_wipes_the_screen_but_keeps_the_scrollback() {
        let mut app = app();
        opened(&mut app, "s-1");
        let before = app.entries.len();
        opened(&mut app, "s-2");
        assert_eq!(app.entries[before], Entry::Spacer);
        assert_eq!(app.session_id().as_deref(), Some("s-2"));
    }

    fn mail_page(ids: &[&str], next: Option<&str>, capped: bool) -> MailListing {
        MailListing {
            configured: true,
            messages: ids
                .iter()
                .map(|id| MailSummary {
                    id: (*id).into(),
                    from: "Anna de Vries <anna@example.com>".into(),
                    subject: format!("Subject {id}"),
                    date: "Tue, 10 Nov 2026 09:12:00 +0100".into(),
                    snippet: "s".into(),
                })
                .collect(),
            next: next.map(Into::into),
            capped,
        }
    }

    fn mail_message(body: &str) -> MailMessage {
        MailMessage {
            id: "m2".into(),
            account: "gmail".into(),
            from: "Anna <anna@example.com>".into(),
            to: "me@example.com".into(),
            subject: "Viewing".into(),
            date: "Tue, 10 Nov 2026 09:12:00 +0100".into(),
            body: body.into(),
            truncated: false,
            in_inbox: true,
            archived: false,
            in_spam: false,
        }
    }

    #[test]
    fn mail_asks_for_the_inbox_or_a_search_and_help_lists_it() {
        let mut app = app();
        assert_eq!(
            type_line(&mut app, "/mail"),
            vec![Effect::Mail { query: String::new(), after: None, more: false }]
        );
        assert_eq!(
            type_line(&mut app, "/mail from:anna newer_than:7d"),
            vec![Effect::Mail { query: "from:anna newer_than:7d".into(), after: None, more: false }]
        );
        assert!(COMMANDS.contains(&"/mail"));
        type_line(&mut app, "/help");
        assert!(last_text(&app).contains("/mail"));
    }

    #[test]
    fn mail_says_so_when_gmail_is_not_connected_and_opens_nothing() {
        let mut app = app();
        app.handle(Event::Mail(Ok(MailListing {
            configured: false,
            messages: Vec::new(),
            next: None,
            capped: false,
        })));
        assert!(app.mail.is_none());
        assert!(last_text(&app).contains("Gmail is not connected"));
        assert!(last_text(&app).contains("other mail accounts are in the Mail tab"));
    }

    #[test]
    fn a_mail_is_picked_by_arrow_or_number_read_and_esc_goes_back_to_the_list_and_then_to_the_chat() {
        let mut app = app();
        type_line(&mut app, "/mail from:anna");
        app.handle(Event::Mail(Ok(mail_page(&["m1", "m2", "m3"], None, false))));
        assert_eq!(app.mail.as_ref().unwrap().query, "from:anna");

        assert_eq!(app.handle(key(KeyCode::Enter)), vec![Effect::MailRead("m1".into())]);
        app.handle(Event::MailRead(Ok(mail_message("Hi,\r\nSee you at two."))));
        app.handle(key(KeyCode::Esc));
        assert!(app.mail.as_ref().unwrap().open.is_none());

        app.handle(key(KeyCode::Down));
        assert_eq!(app.handle(key(KeyCode::Enter)), vec![Effect::MailRead("m2".into())]);
        app.handle(Event::MailRead(Ok(mail_message("Hi,\r\nSee you at two."))));
        let open = app.mail.as_ref().unwrap().open.as_ref().unwrap();
        let text: Vec<String> = open.lines.iter().map(ToString::to_string).collect();
        assert_eq!(text[0], "Viewing");
        assert!(text[1].contains("Anna <anna@example.com>") && text[3].contains("10 Nov 09:12"));
        assert_eq!(&text[5..], ["Hi,", "See you at two."]);
        app.handle(key(KeyCode::Esc));

        app.handle(key(KeyCode::Char('3')));
        assert_eq!(app.handle(key(KeyCode::Enter)), vec![Effect::MailRead("m3".into())]);
        app.handle(Event::MailRead(Ok(mail_message("x"))));
        app.handle(key(KeyCode::Esc));
        app.handle(key(KeyCode::Char('9')));
        assert_eq!(
            app.handle(key(KeyCode::Enter)),
            vec![Effect::MailRead("m3".into())],
            "a number past the list keeps the row"
        );

        app.handle(Event::MailRead(Ok(mail_message("x"))));
        app.handle(key(KeyCode::Esc));
        app.handle(key(KeyCode::Esc));
        assert!(app.mail.is_none());
    }

    #[test]
    fn the_list_asks_for_the_next_page_at_its_end_and_keeps_the_search() {
        let mut app = app();
        type_line(&mut app, "/mail from:anna");
        app.handle(Event::Mail(Ok(mail_page(&["m1", "m2"], Some("2:tok"), false))));
        assert!(app.handle(key(KeyCode::Down)).is_empty());
        let asked = app.handle(key(KeyCode::Down));
        assert_eq!(
            asked,
            vec![Effect::Mail { query: "from:anna".into(), after: Some("2:tok".into()), more: true }]
        );
        assert!(app.handle(key(KeyCode::Down)).is_empty(), "one page is asked for at a time");
        app.handle(Event::MailMore(Ok(mail_page(&["m3"], None, true))));
        let mail = app.mail.as_ref().unwrap();
        assert_eq!((mail.items.len(), mail.next.clone(), mail.capped), (3, None, true));
    }

    #[test]
    fn a_failed_mail_read_says_so_and_keeps_the_list() {
        let mut app = app();
        app.handle(Event::Mail(Ok(mail_page(&["m1"], None, false))));
        app.handle(key(KeyCode::Enter));
        app.handle(Event::MailRead(Err("the backend failed the request (HTTP 424)".into())));
        assert!(app.mail.is_some() && !app.mail.as_ref().unwrap().waiting);
        assert_eq!(app.handle(key(KeyCode::Enter)), vec![Effect::MailRead("m1".into())]);
    }

    fn reading(body: &str) -> App {
        let mut app = app();
        app.handle(Event::Mail(Ok(mail_page(&["m2"], None, false))));
        app.handle(key(KeyCode::Enter));
        assert_eq!(
            app.handle(Event::MailRead(Ok(mail_message(body)))),
            vec![Effect::MailAssist("m2".into())]
        );
        app
    }

    fn reader_text(app: &App) -> Vec<String> {
        app.mail.as_ref().unwrap().open.as_ref().unwrap().lines.iter().map(ToString::to_string).collect()
    }

    fn verdict(spam: bool, instructions: bool, auth: MailAuth) -> MailVerdict {
        MailVerdict {
            spam_or_phishing: spam,
            assistant_instructions: instructions,
            auth,
            auth_domain: Some("example.com".into()),
            reason: "Asks for your bank login".into(),
        }
    }

    #[test]
    fn a_warning_raised_only_by_the_failed_sender_check_does_not_show_the_models_all_clear_reason() {
        let all_clear = MailVerdict {
            reason: "A personal mail, safe to read.".into(),
            ..verdict(false, false, MailAuth::Fail)
        };

        let text: Vec<String> = verdict_lines(&all_clear).iter().map(ToString::to_string).collect();

        assert_eq!(text[0], "Sender check failed");
        assert!(!text.join(" ").to_lowercase().contains("safe"), "{text:?}");
    }

    #[test]
    fn the_reader_shows_no_summary_yet_the_sender_check_and_the_draft_above_the_body() {
        let mut app = reading("Hi");
        app.handle(Event::MailAssist {
            id: "m2".into(),
            result: Ok(MailAssist {
                summary: None,
                verdict: Some(verdict(false, false, MailAuth::Pass)),
                draft: Some(crate::api::MailDraft {
                    body: "Thursday works.".into(),
                    kept_until: Stamp { value: "2026-11-25T12:00:00Z".into() },
                }),
                proposal: None,
                summary_failure: None,
                verdict_failure: None,
            }),
        });
        let text = reader_text(&app);
        assert_eq!(
            &text[5..],
            [
                "No summary yet",
                "Sender check: DMARC pass (example.com)",
                "Saved draft · Kept until 25 Nov 2026",
                "Thursday works.",
                &"─".repeat(40),
                "Hi"
            ]
        );
        assert!(!text.join("\n").to_lowercase().contains("safe"));
    }

    #[test]
    fn the_verdict_line_names_each_warning_with_the_reason_and_never_says_safe() {
        let text = |v: &MailVerdict| verdict_lines(v).iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(
            text(&verdict(false, false, MailAuth::Missing)),
            ["Sender check: DMARC missing (example.com)"]
        );
        assert_eq!(
            text(&verdict(true, true, MailAuth::Fail)),
            [
                "Possible phishing · Contains instructions for the assistant · Sender check failed",
                "Asks for your bank login",
                "Sender check: DMARC fail (example.com)"
            ]
        );
        for v in [
            verdict(false, false, MailAuth::Pass),
            verdict(true, false, MailAuth::Pass),
            verdict(false, false, MailAuth::Fail),
        ] {
            assert!(!text(&v).join(" ").to_lowercase().contains("safe"));
        }
    }

    #[test]
    fn a_failed_assist_read_is_one_line_and_a_late_one_for_another_mail_is_dropped() {
        let mut app = reading("Hi");
        app.handle(Event::MailAssist { id: "m1".into(), result: Ok(MailAssist::default()) });
        assert_eq!(reader_text(&app).len(), 6);
        app.handle(Event::MailAssist { id: "m2".into(), result: Err("the backend does not answer".into()) });
        let text = reader_text(&app);
        assert_eq!(
            &text[5..],
            ["Mail assist could not be read: the backend does not answer", &"─".repeat(40), "Hi"]
        );
    }

    #[test]
    fn d_in_the_reader_discusses_the_mail_and_the_session_it_opens_replaces_the_mail() {
        let mut app = reading("Hi");
        assert_eq!(app.handle(key(KeyCode::Char('d'))), vec![Effect::DiscussMail("m2".into())]);
        let fx = app.handle(Event::Discussed(Ok(session("s-9", vec![]))));
        assert!(app.mail.is_none());
        assert_eq!(app.session_id().as_deref(), Some("s-9"));
        assert_eq!(fx, vec![Effect::Follow(Some("s-9".into())), Effect::ListSessions]);

        let mut app = reading("Hi");
        app.handle(key(KeyCode::Char('d')));
        app.handle(Event::Discussed(Err("mail-not-found".into())));
        assert!(app.mail.as_ref().unwrap().open.is_some());
        assert!(last_text(&app).contains("Discuss in chat failed: mail-not-found"));
    }

    #[test]
    fn mail_rows_show_the_sender_name_the_subject_and_the_date_as_the_header_wrote_it() {
        let item = mail_page(&["m1"], None, false).messages.remove(0);
        assert_eq!(mail_sender("Anna <a@x.nl>"), "Anna");
        assert_eq!(mail_sender("\"Vries, Anna\" <a@x.nl>"), "Vries, Anna");
        assert_eq!(mail_sender("<a@x.nl>"), "a@x.nl");
        assert_eq!(mail_sender("a@x.nl"), "a@x.nl");
        assert_eq!(mail_date("last Tuesday"), "last Tuesday");
        let row = mail_row(7, &item);
        assert!(row.starts_with("  7  Anna de Vries") && row.ends_with("10 Nov 09:12"), "{row}");
    }

    #[test]
    fn the_notebook_opens_as_a_page_that_scrolls_and_closes() {
        let mut app = app();
        assert_eq!(type_line(&mut app, "/notebook"), vec![Effect::Notebook]);
        app.handle(Event::Notebook(Ok("# Session log\n\n- I bike to work\n- I live in Utrecht".into())));
        let page = app.page.as_ref().unwrap();
        assert_eq!(page.title, "NOTEBOOK");
        assert_eq!(page.lines[2].to_string(), "• I bike to work");
        app.handle(key(KeyCode::End));
        assert_eq!(app.page.as_ref().unwrap().scroll, 3);
        app.handle(Event::Paste("ignored".into()));
        app.handle(key(KeyCode::Esc));
        assert!(app.page.is_none() && app.prompt.text().is_empty());
    }

    #[test]
    fn the_audit_export_lists_every_page() {
        let mut app = app();
        assert_eq!(type_line(&mut app, "/audit"), vec![Effect::Audit]);
        app.handle(Event::Audit(Ok(vec![
            AuditPage { path: "index.md".into(), title: "Index".into(), markdown: "[[Me]]".into() },
            AuditPage { path: "subjects/me.md".into(), title: "Me".into(), markdown: "- I bike".into() },
        ])));
        let lines: Vec<String> = app.page.as_ref().unwrap().lines.iter().map(ToString::to_string).collect();
        assert_eq!(lines, vec!["Index", "index.md", "[[Me]]", "", "Me", "subjects/me.md", "• I bike"]);
    }

    #[test]
    fn onboarding_and_new_sessions_are_opened_by_the_user() {
        let mut app = app();
        assert_eq!(type_line(&mut app, "/onboarding"), vec![Effect::OpenSession { onboarding: true }]);
        assert_eq!(app.handle(ctrl('n')), vec![Effect::OpenSession { onboarding: false }]);
    }

    #[test]
    fn unknown_commands_and_closing_nothing_are_explained() {
        let mut app = app();
        type_line(&mut app, "/bogus");
        assert_eq!(last_text(&app), "Unknown command: /bogus. Type /help.");
        assert!(type_line(&mut app, "/close").is_empty());
        assert_eq!(last_text(&app), "No Session is open. The next Message opens one.");
    }

    #[test]
    fn an_empty_session_list_says_so_in_a_toast() {
        let mut app = app();
        app.handle(ctrl('o'));
        assert!(app.picker.is_none() && app.toast.is_some());
        let later = app.now + Duration::from_secs(5);
        app.handle(Event::Tick { now: later, clock: "09:31".into() });
        assert!(app.toast.is_none());
    }

    #[test]
    fn sidebar_follows_width_until_toggled() {
        let mut app = app();
        app.handle(Event::Resize(120));
        assert!(app.sidebar_shown());
        app.handle(Event::Resize(80));
        assert!(!app.sidebar_shown());
        app.handle(ctrl('b'));
        app.handle(Event::Resize(60));
        assert!(app.sidebar_shown(), "the user's choice sticks");
    }

    #[test]
    fn name_renames_the_assistant_and_its_replies_carry_the_new_name() {
        let mut app = app();
        assert_eq!(type_line(&mut app, "/name"), vec![]);
        assert!(last_text(&app).contains("Name: Milo"));
        assert_eq!(type_line(&mut app, "/name Sam Juno"), vec![Effect::RenameAssistant("Sam Juno".into())]);

        app.handle(Event::Renamed(Ok("Sam Juno".into())));

        assert_eq!(app.assistant_name, "Sam Juno");
        let Entry::Chat { label, .. } = app.chat(Role::Assistant, "09:30".into(), Body::Lines(vec![])) else {
            panic!("a chat entry")
        };
        assert_eq!(label, "Sam Juno");
    }

    #[test]
    fn quit_by_key_or_command() {
        let mut app = app();
        assert_eq!(app.handle(ctrl('q')), vec![Effect::Quit]);
        assert!(app.quit);
        assert_eq!(type_line(&mut super::tests::app(), "/exit"), vec![Effect::Quit]);
    }

    fn model_list(current: Option<&str>, available: &[&str]) -> ModelList {
        ModelList {
            current: current.map(str::to_string),
            available: available.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn model_command_with_no_arg_fetches_the_list() {
        let mut app = app();
        assert_eq!(type_line(&mut app, "/model"), vec![Effect::ListModels]);
    }

    #[test]
    fn model_command_with_a_name_switches_directly() {
        let mut app = app();
        assert_eq!(type_line(&mut app, "/model gemma-4"), vec![Effect::SwitchModel("gemma-4".into())]);
    }

    #[test]
    fn models_event_opens_picker_with_current_preselected() {
        let mut app = app();
        app.handle(Event::Models(Ok(model_list(Some("qwen3"), &["gemma-4", "qwen3"]))));
        let picker = app.model_picker.as_ref().unwrap();
        assert_eq!(picker.items, vec!["gemma-4", "qwen3"]);
        assert_eq!(picker.current.as_deref(), Some("qwen3"));
        assert_eq!(picker.selected, 1);
    }

    #[test]
    fn model_picker_enter_switches_and_esc_closes() {
        let mut app = app();
        // qwen3 is current → selected = 1; navigate Up to gemma-4 then Enter
        app.handle(Event::Models(Ok(model_list(Some("qwen3"), &["gemma-4", "qwen3"]))));
        app.handle(key(KeyCode::Up));
        assert_eq!(app.handle(key(KeyCode::Enter)), vec![Effect::SwitchModel("gemma-4".into())]);
        assert!(app.model_picker.is_none());

        app.handle(Event::Models(Ok(model_list(Some("qwen3"), &["gemma-4", "qwen3"]))));
        assert!(app.handle(key(KeyCode::Esc)).is_empty());
        assert!(app.model_picker.is_none());
    }

    #[test]
    fn picking_the_current_model_loads_nothing() {
        let mut app = app();
        // gemma-4 is current and selected → Enter does nothing
        app.handle(Event::Models(Ok(model_list(Some("gemma-4"), &["gemma-4", "qwen3"]))));
        assert!(app.handle(key(KeyCode::Enter)).is_empty());
    }

    #[test]
    fn model_switched_shows_the_new_model_name() {
        let mut app = app();
        app.handle(Event::ModelSwitched(Ok(model_list(Some("gemma-4"), &["gemma-4"]))));
        assert_eq!(last_text(&app), "Model: gemma-4");
        assert_eq!(app.current_model.as_deref(), Some("gemma-4"));
    }

    #[test]
    fn model_switch_errors_show_friendly_messages() {
        let mut app = app();
        app.handle(Event::ModelSwitched(Err(
            "model-not-served: The model server serves no model named x".into()
        )));
        assert_eq!(last_text(&app), "The model server serves no model by that name.");

        app.handle(Event::ModelSwitched(Err(
            "model-fixed: The model server serves only the model it started with".into(),
        )));
        assert_eq!(last_text(&app), "The model server serves only the model it started with.");

        app.handle(Event::ModelSwitched(Err("the backend failed the request (HTTP 503)".into())));
        assert_eq!(last_text(&app), "The model server did not answer.");
    }

    fn memory_failure(session: &str, answers: &[String], shortfall: MemoryShortfall) -> Event {
        let Event::Reply(event) = reply(ReplyEventKind::FAILED, session, answers, "") else { unreachable!() };
        Event::Reply(ReplyEvent {
            failure: Some(FailureReason::OUTOFMEMORY),
            shortfall: Some(shortfall),
            ..event
        })
    }

    fn shortfall(fits: &[&str], unknown: &[&str]) -> MemoryShortfall {
        MemoryShortfall {
            model: "gemma".into(),
            model_gb: Some(15.0),
            ceiling_gb: Some(14.64),
            fits: fits.iter().map(|s| s.to_string()).collect(),
            size_unknown: unknown.iter().map(|s| s.to_string()).collect(),
            at: Stamp::default(),
        }
    }

    #[test]
    fn a_reply_refused_for_memory_says_what_did_not_fit_and_what_to_do() {
        let mut app = app();
        opened(&mut app, "s-1");
        let ids = vec![sent_id(&type_line(&mut app, "hello"))];
        let fx = app.handle(memory_failure("s-1", &ids, shortfall(&["small"], &["other"])));
        assert_eq!(
            last_text(&app),
            "Not enough memory for gemma: needs 15.0 GB, 14.6 GB free. Close other apps, /retry, or /model small."
        );
        assert!(fx.contains(&Effect::ModelHealth));
    }

    #[test]
    fn the_memory_message_falls_back_to_a_model_of_unknown_size_and_leaves_out_absent_numbers() {
        let unknown = MemoryShortfall { model_gb: None, ceiling_gb: None, ..shortfall(&[], &["qwen"]) };
        assert_eq!(
            memory_failure_text(&unknown),
            "Not enough memory for gemma. Close other apps, /retry, or /model qwen (size unknown)."
        );
        let nothing = MemoryShortfall { ceiling_gb: None, ..shortfall(&[], &[]) };
        assert_eq!(
            memory_failure_text(&nothing),
            "Not enough memory for gemma: needs 15.0 GB. Close other apps or /retry."
        );
    }

    #[test]
    fn retry_asks_again_for_the_failed_messages_once() {
        let mut app = app();
        opened(&mut app, "s-1");
        let ids = vec![sent_id(&type_line(&mut app, "hello"))];
        app.handle(reply(ReplyEventKind::FAILED, "s-1", &ids, ""));
        assert_eq!(
            type_line(&mut app, "/retry"),
            vec![Effect::Retry { session_id: "s-1".into(), answers: ids.clone() }]
        );
        assert_eq!(app.status().0, Status::Working);
        assert!(type_line(&mut app, "/retry").is_empty());
        assert_eq!(last_text(&app), "No failed reply in this Session to retry.");
    }

    #[test]
    fn retry_with_nothing_left_stops_waiting() {
        let mut app = app();
        opened(&mut app, "s-1");
        let ids = vec![sent_id(&type_line(&mut app, "hello"))];
        app.handle(reply(ReplyEventKind::FAILED, "s-1", &ids, ""));
        type_line(&mut app, "/retry");
        app.handle(reply(ReplyEventKind::DONE, "s-1", &ids, "Hi"));
        app.handle(Event::Polled(Ok(session(
            "s-1",
            vec![assistant("r", "Hi", &ids.iter().map(String::as_str).collect::<Vec<_>>(), Vec::new())],
        ))));
        app.handle(Event::Retried(Ok(None)));
        assert_eq!(app.status().0, Status::Idle);
    }

    #[test]
    fn the_memory_indicator_follows_model_health() {
        let mut app = app();
        assert_eq!(app.memory_label(), None);
        app.handle(Event::Health(Ok(ModelHealth { shortfall: Some(shortfall(&[], &[])), waiting: 2 })));
        assert_eq!(app.memory_label().as_deref(), Some("MEM ✗ · 2 waiting"));
        app.handle(Event::Health(Ok(ModelHealth { shortfall: Some(shortfall(&[], &[])), waiting: 0 })));
        assert_eq!(app.memory_label().as_deref(), Some("MEM ✗"));
        app.handle(Event::Health(Ok(ModelHealth { shortfall: None, waiting: 0 })));
        assert_eq!(app.memory_label(), None);
        assert_eq!(app.handle(Event::HealthDue), vec![Effect::ModelHealth]);
    }
}
