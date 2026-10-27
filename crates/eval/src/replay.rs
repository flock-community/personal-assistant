//! PER-29 prototype. Replays the user's Messages of a recorded Session against a copy of the store as it was before
//! that Session, once per variant, through the real Recall, reply and Extraction, and writes the replies and what
//! each prompt held beside the recorded ones to target/eval/replay/<session>/report.md, rewritten after every turn.
//!
//! The replayed Messages answer the recorded replies, not the replayed ones, so a variant's reply can drift from what
//! the next Message responds to. The report and the store copies are Personal Data and stay under target/ on this
//! machine. The recorded store is copied before it is opened, so the replay never changes it.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Context as _;
use chrono::{DateTime, Utc};
use pa_adapters::outbound::persistence::SqliteStore;
use pa_application::port::outbound::{FactStore, ModelGateway, SessionRepository};
use pa_application::settings::Settings;
use pa_domain::context::{Context, TokenCounter};
use pa_domain::model::{AssistantMessage, Fact, Message, MessageId, Session, SessionId, UserMessage};

use crate::harness::{Backend, RecordingModel, Variant, tokens};
use crate::history;

/// Token counts of the reply prompt, by part. Parts 4 and 6 lead the first current Message; part 4 is counted from
/// the lines that show a recalled Fact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PromptSize {
    pub system: usize,
    pub part4: usize,
    pub part4_shown: usize,
    pub part5_turns: usize,
    pub part5: usize,
    pub dropped: usize,
    pub part6: usize,
    pub current: usize,
}

impl PromptSize {
    fn total(&self) -> usize {
        self.system + self.part5 + self.part6 + self.current
    }
}

/// One reply and what it saw and wrote. `prompt` and `session_state` are None for the recorded Session.
#[derive(Clone, Debug)]
pub struct Turn {
    pub reply: String,
    pub recalled: Vec<Fact>,
    pub prompt: Option<PromptSize>,
    pub session_state: Option<String>,
    pub extracted: Vec<Fact>,
    pub superseded: Vec<Fact>,
}

/// A batch of the recorded Session and the reply that answered it.
#[derive(Clone, Debug)]
pub struct Batch {
    pub messages: Vec<UserMessage>,
    pub reply: AssistantMessage,
}

pub fn batches(session: &Session) -> Vec<Batch> {
    let users: Vec<&UserMessage> = session.user_messages().collect();
    session
        .messages
        .iter()
        .filter_map(|m| match m {
            Message::Assistant(reply) if !reply.answers.is_empty() => Some(reply),
            _ => None,
        })
        .map(|reply| Batch {
            messages: reply
                .answers
                .iter()
                .filter_map(|id| users.iter().find(|u| u.id == *id).map(|u| (*u).clone()))
                .collect(),
            reply: reply.clone(),
        })
        .filter(|batch| !batch.messages.is_empty())
        .collect()
}

/// The Session block that starts with `header` in `text`, up to the next blank line.
fn block<'t>(text: &'t str, header: &str) -> Option<&'t str> {
    let start = text.split("\n\n").position(|b| b.starts_with(header))?;
    text.split("\n\n").nth(start)
}

/// What the prompt held, given the ids of the current batch and the number of Messages before it.
pub fn prompt_size(
    context: &Context,
    batch: &[MessageId],
    recalled: &[Fact],
    history: usize,
    tokens: &dyn TokenCounter,
) -> (PromptSize, Option<String>) {
    let (current, part5): (Vec<&Message>, Vec<&Message>) =
        context.messages.iter().partition(|m| batch.contains(&m.id()));
    let lead = current.first().map_or("", |m| m.text());
    let state = block(lead, "Session state:").map(str::to_string);
    let part4_lines: Vec<&str> = lead
        .lines()
        .filter(|line| recalled.iter().any(|f| line.ends_with(&format!(" · {}", f.statement))))
        .collect();
    let state_tokens = state.as_deref().map_or(0, |s| tokens.count(s));
    let size = PromptSize {
        system: tokens.count(&context.system),
        part4: part4_lines.iter().map(|line| tokens.count(line)).sum(),
        part4_shown: part4_lines.len(),
        part5_turns: part5.len(),
        part5: part5.iter().map(|m| tokens.count(m.text())).sum(),
        dropped: history.saturating_sub(part5.len()),
        part6: state_tokens,
        current: current.iter().map(|m| tokens.count(m.text())).sum::<usize>().saturating_sub(state_tokens),
    };
    (size, state)
}

/// Every Fact extracted from a Message of the store.
fn all_facts(store: &SqliteStore) -> anyhow::Result<Vec<Fact>> {
    let ids: Vec<MessageId> =
        SessionRepository::all(store)?.iter().flat_map(|s| s.messages.iter().map(Message::id)).collect();
    Ok(FactStore::find_by_messages(store, &ids)?)
}

fn superseded_at(facts: &[Fact], at: DateTime<Utc>) -> Vec<Fact> {
    facts.iter().filter(|f| f.valid_to == Some(at)).cloned().collect()
}

fn recorded_turn(store: &SqliteStore, all: &[Fact], batch: &Batch) -> anyhow::Result<Turn> {
    let mut recalled = Vec::new();
    for id in &batch.reply.recalled {
        recalled.extend(FactStore::find_by_id(store, *id)?);
    }
    let ids: Vec<MessageId> = batch.messages.iter().map(|m| m.id).collect();
    let closed = batch.messages.iter().map(|m| m.authored_at).max().unwrap_or(batch.reply.authored_at);
    Ok(Turn {
        reply: batch.reply.text.clone(),
        recalled,
        prompt: None,
        session_state: None,
        extracted: FactStore::find_by_messages(store, &ids)?,
        superseded: superseded_at(all, closed),
    })
}

/// A copy of `source` at `target`, with any SQLite side files of an earlier copy removed.
fn copy(source: &Path, target: &Path) -> anyhow::Result<PathBuf> {
    for suffix in ["", "-journal", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", target.display()));
    }
    std::fs::copy(source, target).with_context(|| format!("copying {}", source.display()))?;
    Ok(target.to_path_buf())
}

pub struct Options {
    pub recorded: PathBuf,
    pub snapshot: PathBuf,
    pub session: Option<String>,
    pub variants: Vec<Variant>,
}

pub async fn run(
    model: Arc<dyn ModelGateway>,
    settings: Settings,
    options: &Options,
) -> anyhow::Result<PathBuf> {
    anyhow::ensure!(options.recorded.is_file(), "no recorded store at {}", options.recorded.display());
    anyhow::ensure!(options.snapshot.is_file(), "no snapshot at {}", options.snapshot.display());
    let base = history::workspace().join("target/eval/replay");
    std::fs::create_dir_all(&base)?;
    let recorded = SqliteStore::open(&copy(&options.recorded, &base.join("recorded.sqlite"))?)?;
    let session = match &options.session {
        Some(id) => SessionRepository::find(&recorded, &SessionId(id.clone()))?
            .ok_or_else(|| anyhow::anyhow!("no Session {id} in the recorded store"))?,
        None => SessionRepository::all(&recorded)?
            .into_iter()
            .filter(|s| {
                s.messages.iter().any(|m| matches!(m, Message::Assistant(r) if !r.answers.is_empty()))
            })
            .max_by_key(|s| s.opened_at)
            .ok_or_else(|| anyhow::anyhow!("the recorded store has no Session with a reply"))?,
    };
    let batches = batches(&session);
    let dir = base.join(&session.id.0);
    std::fs::create_dir_all(&dir)?;
    let report = dir.join("report.md");
    let all = all_facts(&recorded)?;
    let recorded_turns =
        batches.iter().map(|b| recorded_turn(&recorded, &all, b)).collect::<anyhow::Result<Vec<_>>>()?;
    let mut turns: Vec<(String, Vec<Turn>)> = vec![("recorded".into(), recorded_turns)];
    let write = |turns: &[(String, Vec<Turn>)]| {
        std::fs::write(&report, render(&session, &options.snapshot, &batches, turns))
    };
    write(&turns)?;
    for variant in &options.variants {
        turns.push((variant.key().into(), Vec::new()));
        let store =
            SqliteStore::open(&copy(&options.snapshot, &dir.join(format!("{}.sqlite", variant.key())))?)?;
        let backend = Backend::on(
            store,
            Arc::new(RecordingModel::new(model.clone())),
            variant.applied_to(settings.clone()),
            None,
        )?;
        let id = backend.open_session(session.opened_at)?;
        if session.is_onboarding()
            && let Some(Message::Assistant(opening)) = session.messages.first()
        {
            backend.append(
                &id,
                vec![Message::Assistant(AssistantMessage { id: MessageId::mint(), ..opening.clone() })],
            )?;
        }
        for batch in &batches {
            let turn = replay_turn(&backend, &id, batch).await?;
            if let Some((_, list)) = turns.last_mut() {
                list.push(turn);
            }
            write(&turns)?;
        }
    }
    println!("Replay report: {}", report.display());
    Ok(report)
}

async fn replay_turn(backend: &Backend, id: &SessionId, batch: &Batch) -> anyhow::Result<Turn> {
    let history = backend.session(id)?.messages.len();
    let messages: Vec<UserMessage> =
        batch.messages.iter().map(|m| UserMessage { id: MessageId::mint(), ..m.clone() }).collect();
    let ids: Vec<MessageId> = messages.iter().map(|m| m.id).collect();
    backend.clock.fix(batch.reply.authored_at);
    // A reply the model does not give, such as a prompt the engine refused for lack of memory, is recorded and the
    // replay goes on.
    let reply = backend.send(id, messages).await?;
    let closed = batch.messages.iter().map(|m| m.authored_at).max().unwrap_or(batch.reply.authored_at);
    let (prompt, session_state) = match backend.model.last_context() {
        Some(context) => {
            let (size, state) = prompt_size(&context, &ids, &reply.recalled, history, tokens().as_ref());
            (Some(size), state)
        }
        None => (None, None),
    };
    Ok(Turn {
        reply: reply.error.map_or(reply.text, |error| format!("(no reply: {error})")),
        recalled: reply.recalled,
        prompt,
        session_state,
        extracted: FactStore::find_by_messages(&backend.store, &ids)?,
        superseded: superseded_at(&backend.all_facts()?, closed),
    })
}

fn time(at: DateTime<Utc>) -> String {
    at.format("%Y-%m-%d %H:%M UTC").to_string()
}

fn facts(out: &mut String, label: &str, facts: &[Fact]) {
    let _ = writeln!(out, "- {label}: {}", facts.len());
    for fact in facts {
        let closed = fact.valid_to.map(|at| format!(" (closed {})", time(at))).unwrap_or_default();
        let _ = writeln!(
            out,
            "  - {} · {} · {}{closed}",
            fact.valid_from.format("%Y-%m-%d"),
            fact.provenance.name(),
            fact.statement
        );
    }
}

fn quote(text: &str) -> String {
    text.lines().map(|line| format!("> {line}")).collect::<Vec<_>>().join("\n")
}

pub fn render(
    session: &Session,
    snapshot: &Path,
    batches: &[Batch],
    turns: &[(String, Vec<Turn>)],
) -> String {
    let mut out = String::from("# Session replay\n\n");
    let _ = write!(
        out,
        "Session `{}`, opened {}, {} turns. Snapshot `{}`. Written {}.\n\n",
        session.id,
        time(session.opened_at),
        batches.len(),
        snapshot.display(),
        time(Utc::now())
    );
    out.push_str("Replayed Messages answer the recorded replies, not the replayed ones. Token counts are the backend's estimate.\n\n");
    let replayed: Vec<&(String, Vec<Turn>)> = turns.iter().filter(|(name, _)| name != "recorded").collect();
    if !replayed.is_empty() {
        let heads: Vec<String> = replayed
            .iter()
            .map(|(name, _)| format!("{name}: recalled / shown · part 5 turns · dropped · prompt tokens"))
            .collect();
        let _ = write!(out, "| Turn | {} |\n|---|{}\n", heads.join(" | "), "---|".repeat(replayed.len()));
        for index in 0..batches.len() {
            let cells: Vec<String> = replayed
                .iter()
                .map(|(_, list)| {
                    list.get(index).map_or(String::new(), |turn| match turn.prompt {
                        Some(p) => format!(
                            "{} / {} · {} · {} · {}",
                            turn.recalled.len(),
                            p.part4_shown,
                            p.part5_turns,
                            p.dropped,
                            p.total()
                        ),
                        None => turn.reply.replace('\n', " "),
                    })
                })
                .collect();
            let _ = writeln!(out, "| {} | {} |", index + 1, cells.join(" | "));
        }
        out.push('\n');
    }
    for (index, batch) in batches.iter().enumerate() {
        let _ = write!(out, "## Turn {} · {}\n\n", index + 1, time(batch.reply.authored_at));
        let quoted: Vec<String> = batch.messages.iter().map(|m| quote(&m.text)).collect();
        let _ = write!(out, "{}\n\n", quoted.join("\n>\n"));
        for (name, list) in turns {
            let Some(turn) = list.get(index) else { continue };
            let _ = write!(out, "### {name}\n\n{}\n\n", turn.reply);
            if let Some(p) = turn.prompt {
                let _ = writeln!(
                    out,
                    "- Prompt: parts 1 and 2 {} tokens · part 4 {} tokens · part 5 {} turns, {} tokens, {} dropped · part 6 {} tokens · current input {} tokens",
                    p.system, p.part4, p.part5_turns, p.part5, p.dropped, p.part6, p.current
                );
            }
            if let Some(state) = &turn.session_state {
                let indented: Vec<String> = state.lines().map(|line| format!("      {line}")).collect();
                let _ = write!(out, "- Part 6:\n\n{}\n\n", indented.join("\n"));
            }
            facts(&mut out, "Recalled", &turn.recalled);
            facts(&mut out, "Extracted", &turn.extracted);
            facts(&mut out, "Superseded", &turn.superseded);
            out.push('\n');
        }
    }
    out
}
