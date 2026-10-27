//! The server-rendered client: the session list, a Session's conversation with its streamed reply, and the
//! Notebook's Session log, rendered by topcoat over the same inbound port the JSON API uses.

use std::convert::Infallible;

use chrono::{DateTime, Utc};
use futures_util::Stream;
use pa_adapters::inbound::Inbound;
use pa_application::port::inbound::{SendMessages, SendOutcome, SessionView};
use pa_domain::model::{Message, MessageId, SessionId, UserMessage};
use serde::Deserialize;
use tokio::sync::broadcast::error::RecvError;
use topcoat::Result;
use topcoat::context::{Cx, app_context};
use topcoat::router::content::sse::{Event, KeepAlive, Sse};
use topcoat::router::content::{Css, Form, Js};
use topcoat::router::error::{RouterErrorExt, SeeOther, see_other};
use topcoat::router::{RouterBuilder, Slot, layout, page, path_param, route};
use topcoat::view::{View, class, view};

mod params {
    topcoat::router::path_param!(pub id);
}

const STYLESHEET: &str = include_str!("../assets/app.css");
const SCRIPT: &str = include_str!("../assets/app.js");

/// Registers the pages. The router's app context must hold an [`Inbound`].
pub fn pages(builder: RouterBuilder) -> RouterBuilder {
    builder
        .layout(root_layout)
        .page(home)
        .page(conversation)
        .page(session_log)
        .page(audit_export)
        .route(open_session)
        .route(send_message)
        .route(close_session)
        .route(reply_events)
        .route(stylesheet)
        .route(script)
}

fn inbound(cx: &Cx) -> &Inbound {
    app_context::<Inbound>(cx)
}

fn session_id(cx: &Cx) -> SessionId {
    SessionId(path_param::<params::Id>(cx).to_string())
}

fn conversation_url(id: &SessionId) -> String {
    format!("/s/{}", id.0)
}

fn day(at: DateTime<Utc>) -> String {
    at.format("%Y-%m-%d %H:%M").to_string()
}

#[layout("/")]
async fn root_layout(slot: Slot<'_>) -> Result<impl View> {
    Ok(view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8">
                <meta name="viewport" content="width=device-width, initial-scale=1">
                <title>"Milo"</title>
                <link rel="stylesheet" href="/assets/app.css">
                <script src="/assets/app.js" defer=""></script>
            </head>
            <body>
                <header class="top">
                    <a class="brand" href="/">"Milo"</a>
                    <nav>
                        <a href="/">"Sessions"</a>
                        <a href="/log">"Notebook"</a>
                        <a href="/export">"Audit Export"</a>
                    </nav>
                </header>
                <main>(slot)</main>
            </body>
        </html>
    })
}

/// The session list: every Session the user spoke in, newest first, and the controls to open one.
#[page("/")]
async fn home(cx: &Cx) -> Result<impl View> {
    let sessions = inbound(cx).sessions.list().await?;
    Ok(view! {
        <section class="open">
            <form method="post" action="/s">
                <button type="submit" name="onboarding" value="false">"New session"</button>
                <button type="submit" name="onboarding" value="true" class="secondary">"Start onboarding"</button>
            </form>
        </section>
        <section>
            <h1>"Sessions"</h1>
            if sessions.is_empty() {
                <p class="empty">"No sessions yet. Open one and say something."</p>
            }
            <ul class="sessions">
                for session in sessions {
                    <li class=(class!("session", "closed" if session.closed_at.is_some()))>
                        <a href=(conversation_url(&session.id))>
                            <span class="title">(session.title.clone().unwrap_or_else(|| "Untitled session".into()))</span>
                            <span class="meta">
                                (day(session.opened_at))
                                if let Some(thread) = &session.thread {
                                    " · " (thread.clone())
                                }
                                if session.closed_at.is_some() {
                                    " · closed"
                                }
                            </span>
                        </a>
                    </li>
                }
            </ul>
        </section>
    })
}

/// One Session: its Messages, the Facts each reply recalled, the reply being written, and the composer.
#[page("/s/{id}")]
async fn conversation(cx: &Cx) -> Result<impl View> {
    let id = session_id(cx);
    let view = inbound(cx).sessions.get(&id).await?.ok_or_not_found()?;
    let message_count = view.session.messages.len();
    let closed = view.session.is_closed();
    let entries = transcript(&view);
    let heading = view.session.title.clone().unwrap_or_else(|| "Untitled session".into());
    let meta = format!(
        "Opened {}{}{}",
        day(view.session.opened_at),
        view.thread.as_ref().map(|t| format!(" · {t}")).unwrap_or_default(),
        view.session.closed_at.map(|at| format!(" · closed {}", day(at))).unwrap_or_default(),
    );
    let url = conversation_url(&id);
    Ok(view! {
        <section class="conversation">
            <header class="session-header">
                <div>
                    <h1>(heading)</h1>
                    <p class="meta">(meta)</p>
                </div>
                if !closed {
                    <form method="post" action=(format!("{url}/close"))>
                        <button type="submit" class="secondary">"Close session"</button>
                    </form>
                }
            </header>
            <ol class="transcript">
                for entry in entries {
                    <li class=(entry.class)>
                        <div class="text">(entry.text)</div>
                        <div class="meta">(entry.at)</div>
                        if !entry.recalled.is_empty() {
                            <details class="recalled">
                                <summary>"Recalled " (entry.recalled.len()) " earlier facts"</summary>
                                <ul>
                                    for fact in entry.recalled {
                                        <li>(fact)</li>
                                    }
                                </ul>
                            </details>
                        }
                    </li>
                }
            </ol>
            <div
                id="reply"
                class="message assistant streaming"
                hidden=""
                data-events=(format!("{url}/events"))
                data-messages=(message_count.to_string())
            >
                <div class="text"></div>
                <div class="meta stats"></div>
            </div>
            if closed {
                <p class="empty">"This session is closed."</p>
            } else {
                <form class="composer" method="post" action=(format!("{url}/messages"))>
                    <textarea name="text" rows="3" required="" placeholder="Say something" autofocus=""></textarea>
                    <button type="submit">"Send"</button>
                </form>
            }
        </section>
    })
}

struct Entry {
    class: &'static str,
    text: String,
    at: String,
    recalled: Vec<String>,
}

fn transcript(view: &SessionView) -> Vec<Entry> {
    view.session
        .messages
        .iter()
        .filter_map(|message| match message {
            Message::Exchange(_) => None,
            Message::User(m) => Some(Entry {
                class: "message user",
                text: m.text.clone(),
                at: day(m.authored_at),
                recalled: Vec::new(),
            }),
            Message::Assistant(m) => Some(Entry {
                class: "message assistant",
                text: m.text.clone(),
                at: day(m.authored_at),
                recalled: m
                    .recalled
                    .iter()
                    .filter_map(|id| view.recalled.get(id))
                    .map(|f| format!("{} · {}", f.valid_from.format("%Y-%m-%d"), f.statement))
                    .collect(),
            }),
        })
        .collect()
}

/// The Notebook's Session log: a template over Facts (ADR 0008).
#[page("/log")]
async fn session_log(cx: &Cx) -> Result<impl View> {
    let markdown = inbound(cx).sessions.notebook().await?;
    Ok(view! {
        <section>
            <pre class="markdown">(markdown)</pre>
        </section>
    })
}

/// The Audit Export, every page in full: the one surface that hides nothing.
#[page("/export")]
async fn audit_export(cx: &Cx) -> Result<impl View> {
    let pages = inbound(cx).sessions.audit().await?;
    Ok(view! {
        <section>
            <h1>"Audit Export"</h1>
            for page in pages {
                <details class="audit-page">
                    <summary>(page.path)</summary>
                    <pre class="markdown">(page.markdown)</pre>
                </details>
            }
        </section>
    })
}

#[derive(Deserialize)]
struct OpenForm {
    onboarding: bool,
}

#[route(POST "/s")]
async fn open_session(cx: &Cx, Form(form): Form<OpenForm>) -> Result<SeeOther> {
    let view = inbound(cx).sessions.open(form.onboarding).await?;
    Ok(see_other(conversation_url(&view.session.id)))
}

#[derive(Deserialize)]
struct ComposeForm {
    text: String,
}

/// One Utterance from the composer, sent as a Message. The reply streams in on the conversation page.
#[route(POST "/s/{id}/messages")]
async fn send_message(cx: &Cx, Form(form): Form<ComposeForm>) -> Result<SeeOther> {
    let id = session_id(cx);
    let text = form.text.trim();
    if !text.is_empty() {
        let now = Utc::now();
        let message = UserMessage {
            id: MessageId::mint(),
            authored_at: DateTime::from_timestamp_micros(now.timestamp_micros()).unwrap_or(now),
            text: text.to_string(),
            braindump: false,
        };
        let command =
            SendMessages { session_id: Some(id.clone()), client_group_ref: None, messages: vec![message] };
        if let SendOutcome::UnknownSession(_) = inbound(cx).sessions.send(command).await? {
            return Err(topcoat::router::error::not_found().into());
        }
    }
    Ok(see_other(conversation_url(&id)))
}

#[route(POST "/s/{id}/close")]
async fn close_session(cx: &Cx) -> Result<SeeOther> {
    let id = session_id(cx);
    inbound(cx).sessions.close(&id).await?.ok_or_not_found()?;
    Ok(see_other(conversation_url(&id)))
}

/// The reply stream as server-sent events: first the number of stored Messages, so a page that rendered before a
/// reply was stored knows to reload, then the reply so far and every later event of the Session.
#[route(GET "/s/{id}/events")]
async fn reply_events(cx: &Cx) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>> + use<>>> {
    let id = session_id(cx);
    let messages = inbound(cx).sessions.get(&id).await?.ok_or_not_found()?.session.messages.len();
    let subscription = inbound(cx).streams.subscribe(&id);
    let state = Event::new().event("state").data(format!("{{\"messages\":{messages}}}"));
    let first: Vec<Event> = std::iter::once(state).chain(subscription.snapshot.iter().map(event)).collect();
    let rest = futures_util::stream::unfold(subscription.events, |mut events| async move {
        loop {
            match events.recv().await {
                Ok(next) => return Some((Ok(event(&next)), events)),
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return None,
            }
        }
    });
    let stream = futures_util::StreamExt::chain(futures_util::stream::iter(first.into_iter().map(Ok)), rest);
    Ok(Sse::new(stream).keep_alive(KeepAlive::new()))
}

fn event(reply: &pa_adapters::inbound::stream::ReplyEvent) -> Event {
    let name = serde_json::to_value(reply.kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_lowercase))
        .unwrap_or_default();
    Event::new().event(name).data(serde_json::to_string(reply).unwrap_or_default())
}

#[route(GET "/assets/app.css")]
async fn stylesheet() -> Result<Css<&'static str>> {
    Ok(Css(STYLESHEET))
}

#[route(GET "/assets/app.js")]
async fn script() -> Result<Js<&'static str>> {
    Ok(Js(SCRIPT))
}
