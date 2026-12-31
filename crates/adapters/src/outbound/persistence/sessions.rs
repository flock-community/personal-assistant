use std::collections::HashMap;

use chrono::{DateTime, Utc};
use pa_application::port::outbound::{
    ListedSession, PendingExtraction, SessionRepository, SessionStateStore, StoreError,
};
use pa_domain::connector::{ToolCall, ToolExchange};
use pa_domain::context::SessionState;
use pa_domain::model::{
    AssistantMessage, ClientGroupRef, ConnectorExchange, FactId, Message, MessageId, Mode, ModeId, Session,
    SessionId, UserMessage,
};
use rusqlite::{Connection, OptionalExtension, Row, params};

use super::SqliteStore;
use super::approvals::{links_from_json, links_to_json};
use super::attachments::attachments_of;
use super::codec::{Id, decode_instant, encode_instant, join_ids, message_id, split_ids, thread_id};

const SESSION_COLUMNS: &str = "id, opened_at, client_group_ref, thread_id, closed_at, title";

fn to_session(row: &Row<'_>) -> rusqlite::Result<Session> {
    Ok(Session {
        id: SessionId(row.get(0)?),
        opened_at: decode_instant(row.get(1)?),
        client_group_ref: row.get::<_, Option<String>>(2)?.map(ClientGroupRef),
        messages: Vec::new(),
        thread_id: row.get::<_, Option<Id>>(3)?.map(thread_id),
        closed_at: row.get::<_, Option<i64>>(4)?.map(decode_instant),
        title: row.get(5)?,
        interrupted: Vec::new(),
    })
}

fn to_message(row: &Row<'_>) -> rusqlite::Result<Message> {
    let id = message_id(row.get(0)?);
    let authored_at = decode_instant(row.get(2)?);
    let text: String = row.get(3)?;
    let role: String = row.get(1)?;
    match role.as_str() {
        "USER" => {
            // Any Mode the catalog ever held, retired or not (ADR 0043).
            let mode = ModeId(row.get(6)?);
            Ok(Message::User(UserMessage { id, authored_at, text, mode, attachments: Vec::new() }))
        }
        "ASSISTANT" => Ok(Message::Assistant(AssistantMessage {
            id,
            authored_at,
            text,
            answers: split_ids(&row.get::<_, String>(4)?).into_iter().map(MessageId).collect(),
            recalled: split_ids(&row.get::<_, String>(5)?).into_iter().map(FactId).collect(),
        })),
        other => Err(rusqlite::Error::FromSqlConversionFailure(
            1,
            rusqlite::types::Type::Text,
            format!("unknown role {other}").into(),
        )),
    }
}

fn find_session(c: &Connection, id: &SessionId) -> rusqlite::Result<Option<Session>> {
    let Some(mut session) = c
        .query_row(&format!("SELECT {SESSION_COLUMNS} FROM sessions WHERE id = ?1"), [&id.0], to_session)
        .optional()?
    else {
        return Ok(None);
    };
    // The rowid keeps the order in which Messages were appended.
    session.messages = c
        .prepare("SELECT id, role, authored_at, text, answers, recalled, mode FROM messages WHERE session_id = ?1 ORDER BY rowid")?
        .query_map([&id.0], to_message)?
        .collect::<rusqlite::Result<_>>()?;
    for message in &mut session.messages {
        if let Message::User(user) = message {
            user.attachments = attachments_of(c, user.id)?;
        }
    }
    session.interrupted = c
        .prepare("SELECT id FROM messages WHERE session_id = ?1 AND interrupted = 1 ORDER BY rowid")?
        .query_map([&id.0], |r| r.get(0).map(message_id))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Some(session))
}

fn append(c: &Connection, id: &SessionId, messages: &[Message]) -> rusqlite::Result<Vec<Message>> {
    let known: bool =
        c.query_row("SELECT count(*) FROM sessions WHERE id = ?1", [&id.0], |r| r.get::<_, i64>(0))? > 0;
    if !known {
        return Ok(Vec::new());
    }
    let mut appended = Vec::new();
    for message in messages {
        // A Connector exchange is stored with its reply, not as a Message.
        let (role, answers, recalled, mode) = match message {
            Message::User(user) => ("USER", None, None, user.mode.0.as_str()),
            Message::Assistant(reply) => (
                "ASSISTANT",
                Some(join_ids(&reply.answers)),
                Some(join_ids(&reply.recalled)),
                Mode::Sparring.code(),
            ),
            Message::Exchange(_) => continue,
        };
        let inserted = c.execute(
            "INSERT INTO messages (id, session_id, role, authored_at, text, answers, recalled, mode)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) ON CONFLICT (id) DO NOTHING",
            params![
                Id(message.id().0),
                id.0,
                role,
                encode_instant(message.authored_at()),
                message.text(),
                answers,
                recalled,
                mode
            ],
        )?;
        if inserted == 1 {
            appended.push(message.clone());
        }
    }
    Ok(appended)
}

fn insert_exchanges(
    c: &Connection,
    id: &SessionId,
    reply: &AssistantMessage,
    exchanges: &[ToolExchange],
) -> rusqlite::Result<()> {
    for (position, exchange) in exchanges.iter().enumerate() {
        c.execute(
            "INSERT INTO connector_exchanges (id, session_id, reply_id, position, call_id, model_tool, arguments, result, connector_content, authored_at, links)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                Id(uuid::Uuid::new_v4()),
                id.0,
                Id(reply.id.0),
                position as i64,
                exchange.call.id,
                exchange.call.name,
                exchange.call.arguments,
                exchange.result,
                exchange.connector_content,
                encode_instant(reply.authored_at),
                links_to_json(&exchange.links),
            ],
        )?;
    }
    Ok(())
}

impl SessionRepository for SqliteStore {
    fn find(&self, id: &SessionId) -> Result<Option<Session>, StoreError> {
        self.with(|c| find_session(c, id))
    }

    fn listed(&self) -> Result<Vec<ListedSession>, StoreError> {
        self.with(|c| {
            c.prepare(&format!(
                "SELECT {SESSION_COLUMNS},
                        COALESCE((SELECT MAX(m.authored_at) FROM messages m WHERE m.session_id = s.id), s.opened_at)
                 FROM sessions s
                 WHERE s.title IS NOT NULL
                    OR EXISTS (SELECT 1 FROM messages m WHERE m.session_id = s.id AND m.role = 'USER')
                 ORDER BY s.opened_at DESC"
            ))?
            .query_map([], |row| {
                let s = to_session(row)?;
                Ok(ListedSession {
                    id: s.id,
                    opened_at: s.opened_at,
                    closed_at: s.closed_at,
                    thread_id: s.thread_id,
                    title: s.title,
                    last_activity_at: decode_instant(row.get(6)?),
                })
            })?
            .collect()
        })
    }

    fn all(&self) -> Result<Vec<Session>, StoreError> {
        self.with(|c| {
            let ids: Vec<String> = c
                .prepare("SELECT id FROM sessions ORDER BY rowid")?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let mut sessions = Vec::new();
            for id in ids {
                sessions.extend(find_session(c, &SessionId(id))?);
            }
            Ok(sessions)
        })
    }

    fn find_by_group_ref(&self, reference: &ClientGroupRef) -> Result<Option<Session>, StoreError> {
        self.with(|c| {
            let id: Option<String> = c
                .query_row("SELECT id FROM sessions WHERE client_group_ref = ?1", [&reference.0], |r| {
                    r.get(0)
                })
                .optional()?;
            match id {
                Some(id) => find_session(c, &SessionId(id)),
                None => Ok(None),
            }
        })
    }

    fn open(&self, session: &Session) -> Result<SessionId, StoreError> {
        self.atomic(|c| {
            c.execute(
                "INSERT INTO sessions (id, opened_at, client_group_ref) VALUES (?1, ?2, ?3) ON CONFLICT (client_group_ref) DO NOTHING",
                params![session.id.0, encode_instant(session.opened_at), session.client_group_ref.as_ref().map(|r| &r.0)],
            )?;
            match &session.client_group_ref {
                None => Ok(session.id.clone()),
                Some(reference) => {
                    c.query_row("SELECT id FROM sessions WHERE client_group_ref = ?1", [&reference.0], |r| r.get(0)).map(SessionId)
                }
            }
        })
    }

    fn update(
        &self,
        id: &SessionId,
        change: &mut dyn FnMut(&mut Session),
    ) -> Result<Option<Session>, StoreError> {
        self.atomic(|c| {
            let Some(mut session) = find_session(c, id)? else { return Ok(None) };
            change(&mut session);
            c.execute(
                "UPDATE sessions SET thread_id = ?1, closed_at = ?2, title = ?3 WHERE id = ?4",
                params![
                    session.thread_id.map(|t| Id(t.0)),
                    session.closed_at.map(encode_instant),
                    session.title,
                    id.0
                ],
            )?;
            find_session(c, id)
        })
    }

    fn append(&self, id: &SessionId, messages: &[Message]) -> Result<Vec<Message>, StoreError> {
        self.atomic(|c| append(c, id, messages))
    }

    fn append_reply(
        &self,
        id: &SessionId,
        reply: &AssistantMessage,
        exchanges: &[ToolExchange],
    ) -> Result<(), StoreError> {
        self.atomic(|c| {
            if append(c, id, &[Message::Assistant(reply.clone())])?.is_empty() {
                return Ok(());
            }
            insert_exchanges(c, id, reply, exchanges)?;
            c.execute("INSERT INTO pending_extractions (reply_id) VALUES (?1)", [Id(reply.id.0)])?;
            Ok(())
        })
    }

    fn interrupt(&self, id: &SessionId, messages: &[MessageId]) -> Result<(), StoreError> {
        self.atomic(|c| {
            for message in messages {
                c.execute(
                    "UPDATE messages SET interrupted = 1 WHERE session_id = ?1 AND id = ?2 AND role = 'USER'",
                    params![id.0, Id(message.0)],
                )?;
            }
            Ok(())
        })
    }

    fn open_with_exchange(
        &self,
        session: &Session,
        opening: &AssistantMessage,
        exchange: &ToolExchange,
    ) -> Result<(), StoreError> {
        self.atomic(|c| {
            c.execute(
                "INSERT INTO sessions (id, opened_at) VALUES (?1, ?2)",
                params![session.id.0, encode_instant(session.opened_at)],
            )?;
            append(c, &session.id, &[Message::Assistant(opening.clone())])?;
            insert_exchanges(c, &session.id, opening, std::slice::from_ref(exchange))
        })
    }

    fn exchanges(&self, id: &SessionId) -> Result<HashMap<MessageId, Vec<ConnectorExchange>>, StoreError> {
        self.with(|c| {
            let rows: Vec<(MessageId, ConnectorExchange)> = c
                .prepare(
                    "SELECT reply_id, id, authored_at, call_id, model_tool, arguments, result, connector_content, links
                     FROM connector_exchanges WHERE session_id = ?1 ORDER BY rowid",
                )?
                .query_map([&id.0], |r| {
                    Ok((
                        message_id(r.get(0)?),
                        ConnectorExchange {
                            id: message_id(r.get(1)?),
                            authored_at: decode_instant(r.get(2)?),
                            exchange: ToolExchange {
                                call: ToolCall { id: r.get(3)?, name: r.get(4)?, arguments: r.get(5)? },
                                result: r.get(6)?,
                                connector_content: r.get::<_, i64>(7)? == 1,
                                links: links_from_json(&r.get::<_, String>(8)?)?,
                            },
                        },
                    ))
                })?
                .collect::<rusqlite::Result<_>>()?;
            let mut by_reply: HashMap<MessageId, Vec<ConnectorExchange>> = HashMap::new();
            for (reply, exchange) in rows {
                by_reply.entry(reply).or_default().push(exchange);
            }
            Ok(by_reply)
        })
    }

    fn erase_exchange_content(
        &self,
        reply_id: MessageId,
        model_tool: &str,
        arguments: &str,
    ) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "UPDATE connector_exchanges SET result = '', arguments = '{}', connector_content = 0, links = '[]'
                 WHERE reply_id = ?1 AND model_tool = ?2 AND arguments = ?3",
                params![Id(reply_id.0), model_tool, arguments],
            )
        })
        .map(drop)
    }

    fn blank_unused_exchanges(&self, opened_before: DateTime<Utc>) -> Result<usize, StoreError> {
        self.with(|c| {
            c.execute(
                "UPDATE connector_exchanges SET result = '', arguments = '{}', links = '[]',
                     connector_content = (SELECT s.title IS NOT NULL FROM sessions s WHERE s.id = session_id)
                 WHERE result <> '' AND session_id IN (
                     SELECT s.id FROM sessions s WHERE s.opened_at < ?1
                     AND NOT EXISTS (SELECT 1 FROM messages m WHERE m.session_id = s.id AND m.role = 'USER'))",
                [encode_instant(opened_before)],
            )
        })
    }

    fn pending_extractions(&self) -> Result<Vec<PendingExtraction>, StoreError> {
        self.with(|c| {
            c.prepare(
                "SELECT m.session_id, m.id, p.chunks_done FROM pending_extractions p JOIN messages m ON m.id = p.reply_id ORDER BY m.rowid",
            )?
            .query_map([], |r| {
                Ok(PendingExtraction {
                    session_id: SessionId(r.get(0)?),
                    reply_id: message_id(r.get(1)?),
                    chunks_done: r.get::<_, i64>(2)? as usize,
                })
            })?
            .collect()
        })
    }

    fn chunk_extracted(&self, reply_id: MessageId) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "UPDATE pending_extractions SET chunks_done = chunks_done + 1 WHERE reply_id = ?1",
                [Id(reply_id.0)],
            )
        })
        .map(drop)
    }

    fn extraction_done(&self, reply_id: MessageId) -> Result<(), StoreError> {
        self.with(|c| c.execute("DELETE FROM pending_extractions WHERE reply_id = ?1", [Id(reply_id.0)]))
            .map(drop)
    }

    fn last_user_message_at(&self) -> Result<Option<DateTime<Utc>>, StoreError> {
        self.with(|c| {
            c.query_row("SELECT max(authored_at) FROM messages WHERE role = 'USER'", [], |r| r.get(0))
        })
        .map(|micros: Option<i64>| micros.map(decode_instant))
    }
}

fn json_list(text: String) -> rusqlite::Result<Vec<String>> {
    serde_json::from_str(&text)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e)))
}

fn json_text(items: &[String]) -> String {
    serde_json::to_string(items).expect("a list of strings serialises")
}

impl SessionStateStore for SqliteStore {
    fn find(&self, id: &SessionId) -> Result<Option<SessionState>, StoreError> {
        self.with(|c| {
            c.query_row(
                "SELECT intent, language, constraints, decisions, open_questions, removed_constraints FROM session_states WHERE session_id = ?1",
                [&id.0],
                |r| {
                    Ok(SessionState {
                        intent: r.get(0)?,
                        language: r.get(1)?,
                        constraints: json_list(r.get(2)?)?,
                        decisions: json_list(r.get(3)?)?,
                        open_questions: json_list(r.get(4)?)?,
                        removed_constraints: json_list(r.get(5)?)?,
                    })
                },
            )
            .optional()
        })
    }

    fn save(&self, id: &SessionId, state: &SessionState) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT INTO session_states (session_id, intent, language, constraints, removed_constraints, decisions, open_questions)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT (session_id) DO UPDATE SET
                   intent = excluded.intent, language = excluded.language, constraints = excluded.constraints,
                   removed_constraints = excluded.removed_constraints, decisions = excluded.decisions, open_questions = excluded.open_questions",
                params![
                    id.0,
                    state.intent,
                    state.language,
                    json_text(&state.constraints),
                    json_text(&state.removed_constraints),
                    json_text(&state.decisions),
                    json_text(&state.open_questions),
                ],
            )
        })
        .map(drop)
    }
}
