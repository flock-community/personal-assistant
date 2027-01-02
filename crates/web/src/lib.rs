//! The server-rendered client: the session list, a Session's conversation with its streamed reply, the Approval
//! prompts and the Disclosures under each reply (ADR 0020), the Mode select (ADR 0042), the Notebook, the Audit Export, and
//! the settings with the model switcher (ADR 0024), the Always Approvals and every Disclosure. Rendered by topcoat
//! over the same inbound ports the JSON API uses.

use std::convert::Infallible;

use chrono::{DateTime, Utc};
use futures_util::Stream;
use pa_adapters::inbound::Inbound;
use pa_application::port::inbound::{SendMessages, SendOutcome, SessionView};
use pa_application::port::outbound::ModelSwitch;
use pa_contract::Wire;
use pa_domain::connector::{ApprovalChoice, Disclosure, PendingApproval, ToolKind};
use pa_domain::model::{ApprovalId, DisclosureId, Message, MessageId, Mode, ModeId, SessionId, UserMessage};
use pa_domain::modes::ModeCatalog;
use serde::Deserialize;
use tokio::sync::broadcast::error::RecvError;
use topcoat::Result;
use topcoat::context::{Cx, context};
use topcoat::router::content::sse::{Event, KeepAlive, Sse};
use topcoat::router::content::{Css, Form, Js};
use topcoat::router::error::{RouterErrorExt, SeeOther, see_other};
use topcoat::router::{RouterBuilder, Slot, layout, page, route};
use topcoat::view::{View, class, view};

mod params {
    topcoat::router::path_param!(pub id);
    topcoat::router::path_param!(pub approval);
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
        .page(settings)
        .route(answer_approval)
        .route(switch_model)
        .route(rename_assistant)
        .route(revoke_standing)
        .route(erase_disclosure)
        .route(open_session)
        .route(send_message)
        .route(close_session)
        .route(reply_events)
        .route(stylesheet)
        .route(script)
}

fn inbound(cx: &Cx) -> &Inbound {
    context::<Inbound>(cx)
}

fn session_id(cx: &Cx) -> SessionId {
    SessionId(params::id(cx).to_string())
}

fn conversation_url(id: &SessionId) -> String {
    format!("/s/{}", id.0)
}

fn day(at: DateTime<Utc>) -> String {
    at.format("%Y-%m-%d %H:%M").to_string()
}

#[layout("/")]
async fn root_layout(cx: &Cx, slot: Slot<'_>) -> Result<impl View> {
    let name = inbound(cx).assistant.name().await?;
    Ok(view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8">
                <meta name="viewport" content="width=device-width, initial-scale=1">
                <title>(name.clone())</title>
                <link rel="stylesheet" href="/assets/app.css">
                <script src="/assets/app.js" defer=""></script>
            </head>
            <body>
                <header class="top">
                    <a class="brand" href="/">(name)</a>
                    <nav>
                        <a href="/">"Sessions"</a>
                        <a href="/log">"Notebook"</a>
                        <a href="/export">"Audit Export"</a>
                        <a href="/settings">"Settings"</a>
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
    let approvals: Vec<ApprovalCard> = inbound(cx)
        .approvals
        .pending()
        .await?
        .iter()
        .filter(|approval| approval.session_id == id)
        .map(|approval| ApprovalCard::of(approval, &id))
        .collect();
    let message_count = view.session.messages.len();
    let approval_count = approvals.len();
    let closed = view.session.is_closed();
    let catalog = inbound(cx).modes.catalog().await?;
    let entries = transcript(&view, &catalog);
    let heading = view.session.title.clone().unwrap_or_else(|| "Untitled session".into());
    let meta = format!(
        "Opened {}{}{}",
        day(view.session.opened_at),
        view.thread.as_ref().map(|t| format!(" · {t}")).unwrap_or_default(),
        view.session.closed_at.map(|at| format!(" · closed {}", day(at))).unwrap_or_default(),
    );
    let url = conversation_url(&id);
    let current_mode = catalog.of_session(&view.session).id.clone();
    let menu: Vec<(String, String)> = catalog
        .modes
        .iter()
        .filter(|mode| !mode.retired)
        .map(|mode| (mode.id.0.clone(), mode.name.clone()))
        .collect();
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
                        if !entry.sent.is_empty() {
                            <details class="disclosures">
                                <summary>"Sent out " (entry.sent.len()) " time(s)"</summary>
                                <ul>
                                    for sent in entry.sent {
                                        <li>
                                            <code>(sent.what)</code>
                                            <pre class="arguments">(sent.arguments)</pre>
                                            <form method="post" action=(sent.erase)>
                                                <button type="submit" class="secondary small">"Erase this Disclosure"</button>
                                            </form>
                                        </li>
                                    }
                                </ul>
                            </details>
                        }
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
            for card in approvals {
                <form class="approval" method="post" action=(card.action)>
                    <p><strong>"The assistant asks to " (card.verb) " " (card.connector) "."</strong></p>
                    <p class="meta">"Tool: " (card.tool) ". Nothing is sent until you answer. These are the exact arguments it would send:"</p>
                    <pre class="arguments">(card.arguments)</pre>
                    <input type="text" name="reason" placeholder="Reason, if you refuse (optional)">
                    <div class="choices">
                        for choice in card.choices {
                            <button type="submit" name="choice" value=(choice.0) class=(choice.2)>(choice.1)</button>
                        }
                    </div>
                </form>
            }
            <div
                id="reply"
                class="message assistant streaming"
                hidden=""
                data-events=(format!("{url}/events"))
                data-messages=(message_count.to_string())
                data-approvals=(approval_count.to_string())
            >
                <div class="text"></div>
                <div class="meta stats"></div>
            </div>
            if closed {
                <p class="empty">"This session is closed."</p>
            } else {
                <form class="composer" method="post" action=(format!("{url}/messages"))>
                    <textarea name="text" rows="3" required="" placeholder="Say something" autofocus=""></textarea>
                    <div class="send">
                        <label class="mode" title="How the assistant answers; the session keeps it until you switch">
                            "Mode "
                            <select name="mode">
                                for (id, name) in menu {
                                    if id == current_mode.0 {
                                        <option value=(id) selected="">(name)</option>
                                    } else {
                                        <option value=(id)>(name)</option>
                                    }
                                }
                            </select>
                        </label>
                        <button type="submit">"Send"</button>
                    </div>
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
    sent: Vec<Sent>,
}

/// One Disclosure under the reply it was made for.
struct Sent {
    what: String,
    arguments: String,
    erase: String,
}

impl Sent {
    fn of(disclosure: &Disclosure, back: &str) -> Self {
        Self {
            what: format!(
                "{} · {} {} · {}",
                day(disclosure.disclosed_at),
                disclosure.connector,
                disclosure.tool,
                disclosure.choice.name().to_lowercase()
            ),
            arguments: match &disclosure.destination {
                Some(destination) => format!("{}\n→ {destination}", disclosure.arguments),
                None => disclosure.arguments.clone(),
            },
            erase: format!("/disclosures/{}/erase?back={back}", disclosure.id),
        }
    }
}

/// A request for an Approval, shown in full with the choices its tool offers. The model cannot press these.
struct ApprovalCard {
    action: String,
    verb: &'static str,
    connector: String,
    tool: String,
    arguments: String,
    choices: Vec<(&'static str, &'static str, &'static str)>,
}

impl ApprovalCard {
    fn of(approval: &PendingApproval, session: &SessionId) -> Self {
        Self {
            action: format!("{}/approvals/{}", conversation_url(session), approval.id),
            verb: if approval.kind == ToolKind::Lookup { "read from" } else { "change something in" },
            connector: approval.connector.clone(),
            tool: approval.tool.clone(),
            arguments: approval.call.arguments.clone(),
            choices: approval
                .offered
                .iter()
                .map(|choice| match choice {
                    ApprovalChoice::Once => ("ONCE", "Allow once", ""),
                    ApprovalChoice::Session => ("SESSION", "Allow for this session", "secondary"),
                    ApprovalChoice::Always => ("ALWAYS", "Always allow", "secondary"),
                    ApprovalChoice::Deny => ("DENY", "Refuse", "secondary danger"),
                })
                .collect(),
        }
    }
}

fn transcript(view: &SessionView, catalog: &ModeCatalog) -> Vec<Entry> {
    let mut previous: Option<ModeId> = None;
    view.session
        .messages
        .iter()
        .filter_map(|message| match message {
            Message::Exchange(_) => None,
            Message::User(m) => Some(Entry {
                class: if m.mode == Mode::Braindump.id() { "message user braindump" } else { "message user" },
                text: m.text.clone(),
                // The Mode shows where it changed (ADR 0042), by the name the catalog gives it.
                at: if m.mode
                    != previous
                        .replace(m.mode.clone())
                        .unwrap_or_else(|| catalog.session_default().id.clone())
                {
                    let name = catalog.find(&m.mode).map_or(m.mode.0.as_str(), |mode| mode.name.as_str());
                    format!("{} · {}", day(m.authored_at), name.to_lowercase())
                } else {
                    day(m.authored_at)
                },
                recalled: Vec::new(),
                sent: Vec::new(),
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
                sent: view
                    .disclosures
                    .get(&m.id)
                    .into_iter()
                    .flatten()
                    .map(|d| Sent::of(d, &conversation_url(&view.session.id)))
                    .collect(),
            }),
        })
        .collect()
}

/// The Notebook: the pages the model wrote from Facts (ADR 0025), links shown as page names.
#[page("/log")]
async fn session_log(cx: &Cx) -> Result<impl View> {
    let markdown = inbound(cx).notebook.read().await?.whole();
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
    #[serde(default)]
    mode: Option<String>,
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
            mode: form.mode.map_or_else(ModeId::unspecified, ModeId),
            attachments: Vec::new(),
        };
        let command = SendMessages {
            attached: Default::default(),
            session_id: Some(id.clone()),
            client_group_ref: None,
            messages: vec![message],
        };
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
    // Subscribed before the counts are read: an event after this point arrives on the stream, one before it is counted.
    let subscription = inbound(cx).streams.subscribe(&id);
    let messages = inbound(cx).sessions.get(&id).await?.ok_or_not_found()?.session.messages.len();
    let approvals = inbound(cx).approvals.pending().await?.iter().filter(|a| a.session_id == id).count();
    let state =
        Event::new().event("state").data(format!("{{\"messages\":{messages},\"approvals\":{approvals}}}"));
    let lost = pa_adapters::inbound::stream::lost_event(&id, &inbound(cx).sessions.lost(&id)?);
    let first: Vec<Event> =
        std::iter::once(state).chain(subscription.snapshot.iter().chain(&lost).map(event)).collect();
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
    let name = serde_json::to_value(&reply.kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_lowercase))
        .unwrap_or_default();
    Event::new().event(name).data(Wire::text(reply))
}

#[derive(Deserialize)]
struct AnswerForm {
    choice: String,
    #[serde(default)]
    reason: Option<String>,
}

/// The user's answer to a request for an Approval. The reply then streams in on the conversation page.
#[route(POST "/s/{id}/approvals/{approval}")]
async fn answer_approval(cx: &Cx, Form(form): Form<AnswerForm>) -> Result<SeeOther> {
    let id = session_id(cx);
    let approval = params::approval(cx).parse().map(ApprovalId).ok().ok_or_not_found()?;
    let choice = ApprovalChoice::parse(&form.choice).ok_or_not_found()?;
    inbound(cx).approvals.answer(approval, choice, form.reason, None).await?;
    Ok(see_other(conversation_url(&id)))
}

#[derive(Deserialize, Default)]
struct SettingsQuery {
    #[serde(default)]
    problem: Option<String>,
}

/// Who an Always covers (ADR 0066, ADR 0075): the Mail tab's button, the Mail Inbox Run, or the assistant's own calls.
fn granted_to(origin: pa_domain::connector::ApprovalOrigin, tool: &str) -> &'static str {
    match origin {
        pa_domain::connector::ApprovalOrigin::Button if tool == "label_assistant" => "Mail inbox run",
        pa_domain::connector::ApprovalOrigin::Button => "Mail tab button",
        pa_domain::connector::ApprovalOrigin::Model => "Assistant",
    }
}

/// The model switcher (ADR 0024), the Always Approvals the user can revoke, and every Disclosure (ADR 0020).
#[page("/settings")]
async fn settings(cx: &Cx) -> Result<impl View> {
    let problem = topcoat::router::parse_query_params::<SettingsQuery>(cx).unwrap_or_default().problem;
    let problem = problem.map(|code| match code.as_str() {
        "model-not-served" => "The model server serves no model by that name.",
        "model-fixed" => "The model server serves only the model it started with.",
        "invalid-name" => "A name is 1 to 40 characters on one line.",
        _ => "The model server did not answer.",
    });
    let name = inbound(cx).assistant.name().await?;
    let models = inbound(cx).models.list().await.ok();
    let standing = inbound(cx).approvals.standing_always().await?;
    let disclosures: Vec<Sent> =
        inbound(cx).approvals.disclosures().await?.iter().map(|d| Sent::of(d, "/settings")).collect();
    Ok(view! {
        if let Some(problem) = problem {
            <p class="problem">(problem)</p>
        }
        <section>
            <h1>"Name"</h1>
            <form class="model" method="post" action="/settings/name">
                <input name="name" value=(name) maxlength="40" required="">
                <button type="submit">"Rename"</button>
            </form>
            <p class="meta">"You can also ask the assistant in a Session to go by another name."</p>
        </section>
        <section>
            <h1>"Model"</h1>
            if let Some(models) = models {
                <form class="model" method="post" action="/settings/model">
                    <select name="name">
                        for name in models.available.clone() {
                            if models.current.as_deref() == Some(name.as_str()) {
                                <option value=(name.clone()) selected="">(name)</option>
                            } else {
                                <option value=(name.clone())>(name)</option>
                            }
                        }
                    </select>
                    <button type="submit">"Use this model"</button>
                </form>
                <p class="meta">"Replies, Extraction and Consolidation use it from the next call on, until the backend restarts."</p>
            } else {
                <p class="empty">"The model server did not list its models."</p>
            }
        </section>
        <section>
            <h1>"Always allowed"</h1>
            if standing.is_empty() {
                <p class="empty">"No tool is always allowed."</p>
            }
            <ul class="standing">
                for approval in standing {
                    <li>
                        (approval.connector.clone()) " " (approval.tool.clone()) " · " (granted_to(approval.origin, &approval.tool)) " · since " (day(approval.granted_at))
                        <form method="post" action=(format!("/approvals/standing/{}/revoke", approval.id))>
                            <button type="submit" class="secondary small">"Revoke"</button>
                        </form>
                    </li>
                }
            </ul>
        </section>
        <section>
            <h1>"Disclosures"</h1>
            <p class="meta">"Everything that left this machine, newest first. Erasing a Fact does not reach these: the Connector still holds what it received."</p>
            if disclosures.is_empty() {
                <p class="empty">"Nothing has left this machine."</p>
            }
            <ul class="disclosure-list">
                for sent in disclosures {
                    <li>
                        <code>(sent.what)</code>
                        <pre class="arguments">(sent.arguments)</pre>
                        <form method="post" action=(sent.erase)>
                            <button type="submit" class="secondary small">"Erase this Disclosure"</button>
                        </form>
                    </li>
                }
            </ul>
        </section>
    })
}

#[derive(Deserialize)]
struct NameForm {
    name: String,
}

#[route(POST "/settings/model")]
async fn switch_model(cx: &Cx, Form(form): Form<NameForm>) -> Result<SeeOther> {
    let problem = match inbound(cx).models.switch(&form.name).await {
        Ok(ModelSwitch::Switched(_)) => return Ok(see_other("/settings")),
        Ok(ModelSwitch::NotServed(_)) => "model-not-served",
        Ok(ModelSwitch::Fixed) => "model-fixed",
        Err(_) => "models-unavailable",
    };
    Ok(see_other(format!("/settings?problem={problem}")))
}

#[route(POST "/settings/name")]
async fn rename_assistant(cx: &Cx, Form(form): Form<NameForm>) -> Result<SeeOther> {
    Ok(match inbound(cx).assistant.rename(&form.name).await? {
        Some(_) => see_other("/settings"),
        None => see_other("/settings?problem=invalid-name"),
    })
}

#[route(POST "/approvals/standing/{id}/revoke")]
async fn revoke_standing(cx: &Cx) -> Result<SeeOther> {
    if let Ok(id) = params::id(cx).parse() {
        inbound(cx).approvals.revoke(ApprovalId(id)).await?;
    }
    Ok(see_other("/settings"))
}

#[derive(Deserialize, Default)]
struct BackQuery {
    #[serde(default)]
    back: Option<String>,
}

#[route(POST "/disclosures/{id}/erase")]
async fn erase_disclosure(cx: &Cx) -> Result<SeeOther> {
    if let Ok(id) = params::id(cx).parse() {
        inbound(cx).approvals.erase_disclosure(DisclosureId(id)).await?;
    }
    // Only a page of this server: an outside address is never a target.
    let back = topcoat::router::parse_query_params::<BackQuery>(cx)
        .unwrap_or_default()
        .back
        .filter(|back| back.starts_with('/') && !back.starts_with("//"))
        .unwrap_or_else(|| "/settings".into());
    Ok(see_other(back))
}

#[route(GET "/assets/app.css")]
async fn stylesheet(cx: &Cx) -> Result<Css<&'static str>> {
    Ok(Css(STYLESHEET))
}

#[route(GET "/assets/app.js")]
async fn script(cx: &Cx) -> Result<Js<&'static str>> {
    Ok(Js(SCRIPT))
}
