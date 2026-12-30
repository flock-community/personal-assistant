use std::io;
use std::time::Duration;

use chrono::Local;
use futures_util::StreamExt;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, DisableBracketedPaste, EnableBracketedPaste, KeyEventKind};
use ratatui::crossterm::execute;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinHandle;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::{Error as TungsteniteError, Message as Frame};

use crate::api::{Backend, parse_reply_event, stream_refused, stream_url};
use crate::app::{App, Effect, Event};
use crate::view::draw;

const FRAME: Duration = Duration::from_millis(125);
/// The client's poll: how a stored reply reaches a client whose socket is down (ADR 0011).
const POLL_EVERY: Duration = Duration::from_secs(3);
const REFRESH_EVERY: Duration = Duration::from_secs(30);
/// How often the client asks whether the model server has memory for the model (ADR 0052).
const HEALTH_EVERY: Duration = Duration::from_secs(15);
/// The client's reconnect backoff (docs/spec/streaming.md).
const RETRY: [Duration; 4] =
    [Duration::from_secs(1), Duration::from_secs(2), Duration::from_secs(5), Duration::from_secs(15)];

fn wall_clock() -> String {
    Local::now().format("%H:%M").to_string()
}

/// Runs effects against the backend, each off the UI loop, and answers with events.
struct Driver {
    backend: Backend,
    base_url: String,
    follower: Option<JoinHandle<()>>,
    tx: UnboundedSender<Event>,
}

impl Driver {
    fn run(&mut self, effect: Effect) {
        let (backend, tx) = (self.backend.clone(), self.tx.clone());
        match effect {
            Effect::OpenSession { onboarding } => {
                tokio::spawn(async move {
                    let _ = tx.send(Event::Shown(backend.open_session(onboarding).await));
                });
            }
            Effect::LoadSession(id) => {
                tokio::spawn(async move {
                    let _ = tx.send(Event::Shown(backend.session(&id).await));
                });
            }
            Effect::Poll(id) => {
                tokio::spawn(async move {
                    let _ = tx.send(Event::Polled(backend.session(&id).await));
                });
            }
            Effect::Send(batch) => {
                tokio::spawn(async move {
                    let message_id = batch.messages[0].message_id.value.clone();
                    let _ = tx.send(Event::Sent { message_id, result: backend.send(&batch).await });
                });
            }
            Effect::Close(id) => {
                tokio::spawn(async move {
                    let _ = tx.send(Event::Closed(backend.close_session(&id).await));
                });
            }
            Effect::ListSessions => {
                tokio::spawn(async move {
                    let _ = tx.send(Event::Sessions(backend.sessions().await));
                });
            }
            Effect::Notebook => {
                tokio::spawn(async move {
                    let _ = tx.send(Event::Notebook(backend.notebook().await));
                });
            }
            Effect::Audit => {
                tokio::spawn(async move {
                    let _ = tx.send(Event::Audit(backend.audit().await));
                });
            }
            Effect::ListModels => {
                tokio::spawn(async move {
                    let _ = tx.send(Event::Models(backend.models().await));
                });
            }
            Effect::SwitchModel(name) => {
                tokio::spawn(async move {
                    let _ = tx.send(Event::ModelSwitched(backend.switch_model(&name).await));
                });
            }
            Effect::AssistantName => {
                tokio::spawn(async move {
                    let _ = tx.send(Event::Named(backend.assistant_name().await));
                });
            }
            Effect::RenameAssistant(name) => {
                tokio::spawn(async move {
                    let _ = tx.send(Event::Renamed(backend.rename_assistant(&name).await));
                });
            }
            Effect::ModelHealth => {
                tokio::spawn(async move {
                    let _ = tx.send(Event::Health(backend.model_health().await));
                });
            }
            Effect::Retry { session_id, answers } => {
                tokio::spawn(async move {
                    let _ = tx.send(Event::Retried(backend.retry_reply(&session_id, &answers).await));
                });
            }
            Effect::CancelReply(id) => {
                tokio::spawn(async move {
                    let _ = tx.send(Event::Cancelled(backend.cancel_reply(&id).await));
                });
            }
            Effect::Calendar => {
                tokio::spawn(async move {
                    let _ = tx.send(Event::Calendar(backend.calendar().await));
                });
            }
            Effect::Agenda => {
                tokio::spawn(async move {
                    let _ = tx.send(Event::Agenda(backend.calendar().await));
                });
            }
            Effect::Mail { query, after, more } => {
                tokio::spawn(async move {
                    let listing = backend.mail(&query, after.as_deref()).await;
                    let _ = tx.send(if more { Event::MailMore(listing) } else { Event::Mail(listing) });
                });
            }
            Effect::MailRead(id) => {
                tokio::spawn(async move {
                    let _ = tx.send(Event::MailRead(backend.mail_message(&id).await));
                });
            }
            Effect::MailAssist(id) => {
                tokio::spawn(async move {
                    let result = backend.mail_assist(&id).await;
                    let _ = tx.send(Event::MailAssist { id, result });
                });
            }
            Effect::DiscussMail(id) => {
                tokio::spawn(async move {
                    let _ = tx.send(Event::Discussed(backend.discuss_mail(&id).await));
                });
            }
            Effect::Follow(id) => self.follow(id),
            Effect::Quit => self.follow(None),
        }
    }

    /// The stream is a view: a socket that never opens costs the live text and the meters, and the poll still
    /// brings the stored reply. A dropped socket reconnects with the client's backoff, unless the backend refused it
    /// because the Session is gone.
    fn follow(&mut self, session_id: Option<String>) {
        if let Some(old) = self.follower.take() {
            old.abort();
            let _ = self.tx.send(Event::StreamDown);
        }
        let Some(url) = session_id.and_then(|id| stream_url(&self.base_url, &id)) else { return };
        if url.scheme() != "ws" {
            return;
        }
        let tx = self.tx.clone();
        self.follower = Some(tokio::spawn(async move {
            let mut attempt = 0;
            loop {
                match connect_async(url.as_str()).await {
                    Err(TungsteniteError::Http(response)) if stream_refused(&response) => return,
                    Err(_) => {}
                    Ok((mut socket, _)) => {
                        attempt = 0;
                        if tx.send(Event::StreamUp).is_err() {
                            return;
                        }
                        while let Some(Ok(frame)) = socket.next().await {
                            if let Frame::Text(text) = frame
                                && let Some(event) = parse_reply_event(&text)
                                && tx.send(Event::Reply(event)).is_err()
                            {
                                return;
                            }
                        }
                        if tx.send(Event::StreamDown).is_err() {
                            return;
                        }
                    }
                }
                tokio::time::sleep(RETRY[attempt.min(RETRY.len() - 1)]).await;
                attempt += 1;
            }
        }));
    }
}

/// Key reads block, so they live on their own thread and arrive as events.
fn read_terminal(tx: UnboundedSender<Event>) {
    std::thread::spawn(move || {
        while let Ok(raw) = event::read() {
            let ev = match raw {
                event::Event::Key(k) if k.kind != KeyEventKind::Release => Event::Key(k),
                event::Event::Paste(text) => Event::Paste(text),
                event::Event::Resize(width, _) => Event::Resize(width),
                _ => continue,
            };
            if tx.send(ev).is_err() {
                break;
            }
        }
    });
}

fn tick(tx: UnboundedSender<Event>) {
    tokio::spawn(async move {
        let mut frames = tokio::time::interval(FRAME);
        let mut polls = tokio::time::interval(POLL_EVERY);
        let mut refreshes = tokio::time::interval(REFRESH_EVERY);
        let mut health = tokio::time::interval(HEALTH_EVERY);
        polls.tick().await;
        refreshes.tick().await;
        health.tick().await;
        loop {
            let event = tokio::select! {
                now = frames.tick() => Event::Tick { now: now.into_std(), clock: wall_clock() },
                _ = polls.tick() => Event::PollDue,
                _ = refreshes.tick() => Event::RefreshDue,
                _ = health.tick() => Event::HealthDue,
            };
            if tx.send(event).is_err() {
                break;
            }
        }
    });
}

async fn event_loop(
    terminal: &mut DefaultTerminal,
    mut app: App,
    mut driver: Driver,
    mut rx: UnboundedReceiver<Event>,
) -> io::Result<()> {
    for effect in app.start() {
        driver.run(effect);
    }
    terminal.draw(|f| draw(f, &app))?;
    while let Some(first) = rx.recv().await {
        let mut next = Some(first);
        while let Some(event) = next.take().or_else(|| rx.try_recv().ok()) {
            for effect in app.handle(event) {
                driver.run(effect);
            }
        }
        if app.quit {
            break;
        }
        terminal.draw(|f| draw(f, &app))?;
    }
    Ok(())
}

/// The full-screen client. Returns once the user quits; the terminal is restored.
pub async fn run(base_url: &str) -> io::Result<()> {
    let (tx, rx) = unbounded_channel();
    let mut terminal = ratatui::try_init()?;
    execute!(io::stdout(), EnableBracketedPaste)?;
    let mut app = App::new(base_url, std::time::Instant::now(), wall_clock());
    app.handle(Event::Resize(terminal.size()?.width));
    let driver = Driver {
        backend: Backend::new(base_url),
        base_url: base_url.to_string(),
        follower: None,
        tx: tx.clone(),
    };
    read_terminal(tx.clone());
    tick(tx);
    let result = event_loop(&mut terminal, app, driver, rx).await;
    let _ = execute!(io::stdout(), DisableBracketedPaste);
    ratatui::restore();
    result
}
