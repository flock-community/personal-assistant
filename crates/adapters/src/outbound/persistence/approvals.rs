use chrono::{DateTime, Utc};
use pa_application::port::outbound::{ApprovalStore, DisclosureStore, StoreError};
use pa_domain::connector::{
    ApprovalChoice, ApprovalOrigin, ApprovalStatus, Disclosure, Link, LinkKind, PendingApproval,
    StandingApproval, ToolCall, ToolExchange, ToolKind,
};
use pa_domain::model::{ApprovalId, DisclosureId, MessageId, SessionId};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use super::SqliteStore;
use super::codec::{Id, decode_instant, encode_instant, join_ids, message_id, split_ids};

/// An exchange as the approvals table keeps it, in the shape the Kotlin backend wrote.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredExchange {
    id: String,
    name: String,
    arguments: String,
    result: String,
    connector_content: bool,
    #[serde(default)]
    links: Vec<StoredLink>,
}

/// A link of an exchange as the approvals table and connector_exchanges.links keep it.
#[derive(Clone, Serialize, Deserialize)]
struct StoredLink {
    kind: String,
    id: String,
    title: String,
}

fn stored_links(links: &[Link]) -> Vec<StoredLink> {
    let kind = |kind| match kind {
        LinkKind::Task => "TASK",
        LinkKind::Mail => "MAIL",
    };
    links
        .iter()
        .map(|l| StoredLink { kind: kind(l.kind).into(), id: l.id.clone(), title: l.title.clone() })
        .collect()
}

/// A link of a kind this version does not know is left out.
fn links(stored: Vec<StoredLink>) -> Vec<Link> {
    stored
        .into_iter()
        .filter_map(|l| {
            let kind = match l.kind.as_str() {
                "TASK" => LinkKind::Task,
                "MAIL" => LinkKind::Mail,
                _ => return None,
            };
            Some(Link { kind, id: l.id, title: l.title })
        })
        .collect()
}

pub(super) fn links_to_json(links: &[Link]) -> String {
    serde_json::to_string(&stored_links(links)).expect("links serialise")
}

pub(super) fn links_from_json(text: &str) -> rusqlite::Result<Vec<Link>> {
    serde_json::from_str(text)
        .map(links)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e)))
}

fn to_json(exchanges: &[ToolExchange]) -> String {
    let stored: Vec<StoredExchange> = exchanges
        .iter()
        .map(|e| StoredExchange {
            id: e.call.id.clone(),
            name: e.call.name.clone(),
            arguments: e.call.arguments.clone(),
            result: e.result.clone(),
            connector_content: e.connector_content,
            links: stored_links(&e.links),
        })
        .collect();
    serde_json::to_string(&stored).expect("exchanges serialise")
}

fn from_json(text: &str) -> rusqlite::Result<Vec<ToolExchange>> {
    let stored: Vec<StoredExchange> = serde_json::from_str(text).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })?;
    Ok(stored
        .into_iter()
        .map(|s| ToolExchange {
            call: ToolCall { id: s.id, name: s.name, arguments: s.arguments },
            result: s.result,
            connector_content: s.connector_content,
            links: links(s.links),
        })
        .collect())
}

fn invalid(column: usize, what: &str) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, what.to_string().into())
}

fn choice(text: &str, column: usize) -> rusqlite::Result<ApprovalChoice> {
    ApprovalChoice::parse(text).ok_or_else(|| invalid(column, "unknown choice"))
}

const APPROVAL_COLUMNS: &str = "id, session_id, connector, tool, kind, offered, call_id, model_tool, arguments, arguments_hash, answers, reply_id, exchanges, requested_at, status, choice, reason, result, resumed, progress, diff, group_id, editable, edited";

fn to_approval(row: &Row<'_>) -> rusqlite::Result<PendingApproval> {
    let offered: String = row.get(5)?;
    let progress: Option<String> = row.get(19)?;
    let id = ApprovalId(row.get::<_, Id>(0)?.0);
    Ok(PendingApproval {
        id,
        session_id: SessionId(row.get(1)?),
        connector: row.get(2)?,
        tool: row.get(3)?,
        kind: ToolKind::parse(&row.get::<_, String>(4)?).ok_or_else(|| invalid(4, "unknown kind"))?,
        offered: offered
            .split(' ')
            .filter(|c| !c.is_empty())
            .map(|c| choice(c, 5))
            .collect::<Result<_, _>>()?,
        call: ToolCall { id: row.get(6)?, name: row.get(7)?, arguments: row.get(8)? },
        arguments_hash: row.get(9)?,
        diff: row.get(20)?,
        editable: row.get::<_, i64>(22)? == 1,
        edited: row.get::<_, i64>(23)? == 1,
        answers: split_ids(&row.get::<_, String>(10)?).into_iter().map(MessageId).collect(),
        reply_id: message_id(row.get(11)?),
        exchanges: from_json(&row.get::<_, String>(12)?)?,
        requested_at: decode_instant(row.get(13)?),
        status: ApprovalStatus::parse(&row.get::<_, String>(14)?)
            .ok_or_else(|| invalid(14, "unknown status"))?,
        choice: row.get::<_, Option<String>>(15)?.map(|c| choice(&c, 15)).transpose()?,
        reason: row.get(16)?,
        result: row.get(17)?,
        resumed: row.get::<_, i64>(18)? == 1,
        progress: progress.map(|p| from_json(&p)).transpose()?,
        group: row.get::<_, Option<Id>>(21)?.map_or(id, |group| ApprovalId(group.0)),
    })
}

const STANDING_COLUMNS: &str = "id, connector, tool, session_id, granted_at, origin";

fn to_standing(row: &Row<'_>) -> rusqlite::Result<StandingApproval> {
    Ok(StandingApproval {
        id: ApprovalId(row.get::<_, Id>(0)?.0),
        connector: row.get(1)?,
        tool: row.get(2)?,
        session_id: row.get::<_, Option<String>>(3)?.map(SessionId),
        granted_at: decode_instant(row.get(4)?),
        origin: ApprovalOrigin::parse(&row.get::<_, String>(5)?)
            .ok_or_else(|| invalid(5, "unknown origin"))?,
    })
}

fn list(c: &Connection, filter: &str) -> rusqlite::Result<Vec<PendingApproval>> {
    c.prepare(&format!("SELECT {APPROVAL_COLUMNS} FROM approvals WHERE {filter} ORDER BY rowid"))?
        .query_map([], to_approval)?
        .collect()
}

fn find(c: &Connection, id: ApprovalId) -> rusqlite::Result<Option<PendingApproval>> {
    c.query_row(&format!("SELECT {APPROVAL_COLUMNS} FROM approvals WHERE id = ?1"), [Id(id.0)], to_approval)
        .optional()
}

fn standing_in(
    c: &Connection,
    connector: &str,
    tool: &str,
    session_id: Option<&SessionId>,
    origin: ApprovalOrigin,
) -> rusqlite::Result<Option<StandingApproval>> {
    c.query_row(
        &format!(
            "SELECT {STANDING_COLUMNS} FROM standing_approvals
             WHERE connector = ?1 AND tool = ?2 AND COALESCE(session_id, '') = ?3 AND origin = ?4"
        ),
        params![connector, tool, session_id.map_or("", |s| s.0.as_str()), origin.name()],
        to_standing,
    )
    .optional()
}

fn blanked(stored: Option<String>, model_tool: &str, arguments: &str) -> rusqlite::Result<Option<String>> {
    stored
        .map(|text| {
            let mut exchanges = from_json(&text)?;
            for exchange in &mut exchanges {
                if exchange.call.name == model_tool && exchange.call.arguments == arguments {
                    exchange.call.arguments = "{}".into();
                    exchange.result = String::new();
                    exchange.connector_content = false;
                    exchange.links.clear();
                }
            }
            Ok(to_json(&exchanges))
        })
        .transpose()
}

/// A request of the Session as Erase of a Disclosure reads it. `own` is true when the request is for the erased call.
struct ErasableRow {
    id: String,
    own: bool,
    status: String,
    resumed: bool,
    result: Option<String>,
    exchanges: String,
    progress: Option<String>,
}

impl ApprovalStore for SqliteStore {
    fn save(&self, a: &PendingApproval) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT INTO approvals (id, session_id, connector, tool, kind, offered, call_id, model_tool, arguments,
                   arguments_hash, answers, reply_id, exchanges, requested_at, status, diff, group_id, editable, edited)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
                params![
                    Id(a.id.0),
                    a.session_id.0,
                    a.connector,
                    a.tool,
                    a.kind.name(),
                    a.offered.iter().map(|c| c.name()).collect::<Vec<_>>().join(" "),
                    a.call.id,
                    a.call.name,
                    a.call.arguments,
                    a.arguments_hash,
                    join_ids(&a.answers),
                    Id(a.reply_id.0),
                    to_json(&a.exchanges),
                    encode_instant(a.requested_at),
                    a.status.name(),
                    a.diff,
                    Id(a.group.0),
                    a.editable,
                    a.edited,
                ],
            )
        })
        .map(drop)
    }

    fn find(&self, id: ApprovalId) -> Result<Option<PendingApproval>, StoreError> {
        self.with(|c| find(c, id))
    }

    fn pending(&self) -> Result<Vec<PendingApproval>, StoreError> {
        self.with(|c| list(c, "status = 'PENDING'"))
    }

    fn answer(
        &self,
        id: ApprovalId,
        choice: ApprovalChoice,
        reason: Option<&str>,
        at: DateTime<Utc>,
    ) -> Result<bool, StoreError> {
        let status =
            if choice == ApprovalChoice::Deny { ApprovalStatus::Denied } else { ApprovalStatus::Allowed };
        self.with(|c| {
            c.execute(
                "UPDATE approvals SET status = ?1, choice = ?2, reason = ?3, answered_at = ?4
                 WHERE id = ?5 AND status = 'PENDING'",
                params![status.name(), choice.name(), reason, encode_instant(at), Id(id.0)],
            )
        })
        .map(|updated| updated == 1)
    }

    fn revise(
        &self,
        id: ApprovalId,
        arguments: &str,
        arguments_hash: &str,
        diff: Option<&str>,
    ) -> Result<bool, StoreError> {
        self.with(|c| {
            c.execute(
                "UPDATE approvals SET arguments = ?1, arguments_hash = ?2, diff = ?3, edited = 1
                 WHERE id = ?4 AND status = 'PENDING'",
                params![arguments, arguments_hash, diff, Id(id.0)],
            )
        })
        .map(|updated| updated == 1)
    }

    fn withdraw_pending(&self, session_id: &SessionId) -> Result<Vec<PendingApproval>, StoreError> {
        self.atomic(|c| {
            let withdrawn: Vec<PendingApproval> =
                list(c, "status = 'PENDING'")?.into_iter().filter(|a| &a.session_id == session_id).collect();
            for approval in &withdrawn {
                // A withdrawn request is never continued, so what it holds of earlier calls goes with it.
                c.execute(
                    "UPDATE approvals SET status = 'WITHDRAWN', exchanges = '[]', progress = NULL, result = NULL
                     WHERE id = ?1 AND status = 'PENDING'",
                    [Id(approval.id.0)],
                )?;
            }
            Ok(withdrawn)
        })
    }

    fn of_group(&self, group: ApprovalId) -> Result<Vec<PendingApproval>, StoreError> {
        self.with(|c| {
            c.prepare(&format!(
                "SELECT {APPROVAL_COLUMNS} FROM approvals WHERE COALESCE(group_id, id) = ?1 ORDER BY rowid"
            ))?
            .query_map([Id(group.0)], to_approval)?
            .collect()
        })
    }

    fn answered_not_resumed(&self) -> Result<Vec<PendingApproval>, StoreError> {
        self.with(|c| list(c, "status IN ('ALLOWED', 'DENIED') AND resumed = 0"))
    }

    fn withdrawn_not_told(&self, session_id: &SessionId) -> Result<Vec<PendingApproval>, StoreError> {
        Ok(self
            .with(|c| list(c, "status = 'WITHDRAWN' AND told = 0"))?
            .into_iter()
            .filter(|a| &a.session_id == session_id)
            .collect())
    }

    fn record_result(&self, id: ApprovalId, result: &str) -> Result<(), StoreError> {
        self.with(|c| c.execute("UPDATE approvals SET result = ?1 WHERE id = ?2", params![result, Id(id.0)]))
            .map(drop)
    }

    fn record_progress(&self, id: ApprovalId, exchanges: &[ToolExchange]) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "UPDATE approvals SET progress = ?1 WHERE id = ?2",
                params![to_json(exchanges), Id(id.0)],
            )
        })
        .map(drop)
    }

    fn erase_content(
        &self,
        session_id: &SessionId,
        connector: &str,
        tool: &str,
        arguments: &str,
    ) -> Result<(), StoreError> {
        let model_tool = format!("{connector}_{tool}");
        self.atomic(|c| {
            let rows: Vec<ErasableRow> = c
                .prepare(
                    "SELECT id, connector = ?2 AND tool = ?3 AND arguments = ?4, status, resumed, result, exchanges, progress
                     FROM approvals WHERE session_id = ?1",
                )?
                .query_map(params![session_id.0, connector, tool, arguments], |r| {
                    Ok(ErasableRow {
                        id: r.get(0)?,
                        own: r.get(1)?,
                        status: r.get(2)?,
                        resumed: r.get::<_, i64>(3)? == 1,
                        result: r.get(4)?,
                        exchanges: r.get(5)?,
                        progress: r.get(6)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
            for ErasableRow { id, own, status, resumed, result, exchanges, progress } in rows {
                let clear_arguments = own && (resumed || status == "WITHDRAWN");
                c.execute(
                    "UPDATE approvals SET result = ?1, exchanges = ?2, progress = ?3,
                       arguments = CASE WHEN ?4 THEN '{}' ELSE arguments END,
                       diff = CASE WHEN ?4 THEN NULL ELSE diff END WHERE id = ?5",
                    params![
                        if own { None } else { result },
                        blanked(Some(exchanges), &model_tool, arguments)?,
                        blanked(progress, &model_tool, arguments)?,
                        clear_arguments,
                        id
                    ],
                )?;
            }
            Ok(())
        })
    }

    fn end_session_approvals(&self, session_id: &SessionId) -> Result<(), StoreError> {
        self.with(|c| c.execute("DELETE FROM standing_approvals WHERE session_id = ?1", [&session_id.0]))
            .map(drop)
    }

    fn mark_resumed(&self, id: ApprovalId) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "UPDATE approvals SET resumed = 1, result = NULL, exchanges = '[]', progress = NULL WHERE id = ?1",
                [Id(id.0)],
            )
        })
        .map(drop)
    }

    fn mark_told(&self, ids: &[ApprovalId]) -> Result<(), StoreError> {
        self.atomic(|c| {
            for id in ids {
                c.execute("UPDATE approvals SET told = 1, exchanges = '[]' WHERE id = ?1", [Id(id.0)])?;
            }
            Ok(())
        })
    }

    fn grant(&self, approval: &StandingApproval) -> Result<StandingApproval, StoreError> {
        self.atomic(|c| {
            c.execute(
                "INSERT OR IGNORE INTO standing_approvals (id, connector, tool, session_id, granted_at, origin)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    Id(approval.id.0),
                    approval.connector,
                    approval.tool,
                    approval.session_id.as_ref().map(|s| &s.0),
                    encode_instant(approval.granted_at),
                    approval.origin.name()
                ],
            )?;
            standing_in(c, &approval.connector, &approval.tool, approval.session_id.as_ref(), approval.origin)?
                .ok_or(rusqlite::Error::QueryReturnedNoRows)
        })
    }

    fn standing(
        &self,
        connector: &str,
        tool: &str,
        session_id: &SessionId,
    ) -> Result<Option<StandingApproval>, StoreError> {
        let model = ApprovalOrigin::Model;
        self.with(|c| match standing_in(c, connector, tool, None, model)? {
            Some(always) => Ok(Some(always)),
            None => standing_in(c, connector, tool, Some(session_id), model),
        })
    }

    fn button_always(&self, connector: &str, tool: &str) -> Result<Option<StandingApproval>, StoreError> {
        self.with(|c| standing_in(c, connector, tool, None, ApprovalOrigin::Button))
    }

    fn standing_always(&self) -> Result<Vec<StandingApproval>, StoreError> {
        self.with(|c| {
            c.prepare(&format!(
                "SELECT {STANDING_COLUMNS} FROM standing_approvals WHERE session_id IS NULL ORDER BY rowid"
            ))?
            .query_map([], to_standing)?
            .collect()
        })
    }

    fn revoke_always(&self, id: ApprovalId) -> Result<Option<StandingApproval>, StoreError> {
        self.atomic(|c| {
            let standing = c
                .query_row(
                    &format!("SELECT {STANDING_COLUMNS} FROM standing_approvals WHERE id = ?1 AND session_id IS NULL"),
                    [Id(id.0)],
                    to_standing,
                )
                .optional()?;
            if standing.is_some() {
                c.execute("DELETE FROM standing_approvals WHERE id = ?1", [Id(id.0)])?;
            }
            Ok(standing)
        })
    }
}

const DISCLOSURE_COLUMNS: &str =
    "id, session_id, reply_id, connector, tool, arguments, approval_id, choice, disclosed_at, destination";

fn to_disclosure(row: &Row<'_>) -> rusqlite::Result<Disclosure> {
    Ok(Disclosure {
        id: DisclosureId(row.get::<_, Id>(0)?.0),
        session_id: row.get::<_, Option<String>>(1)?.map(SessionId),
        reply_id: row.get::<_, Option<Id>>(2)?.map(message_id),
        connector: row.get(3)?,
        tool: row.get(4)?,
        arguments: row.get(5)?,
        approval_id: ApprovalId(row.get::<_, Id>(6)?.0),
        choice: choice(&row.get::<_, String>(7)?, 7)?,
        disclosed_at: decode_instant(row.get(8)?),
        destination: row.get(9)?,
    })
}

impl DisclosureStore for SqliteStore {
    fn save(&self, d: &Disclosure) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                &format!("INSERT INTO disclosures ({DISCLOSURE_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"),
                params![
                    Id(d.id.0),
                    d.session_id.as_ref().map(|s| &s.0),
                    d.reply_id.map(|r| Id(r.0)),
                    d.connector,
                    d.tool,
                    d.arguments,
                    Id(d.approval_id.0),
                    d.choice.name(),
                    encode_instant(d.disclosed_at),
                    d.destination
                ],
            )
        })
        .map(drop)
    }

    fn all(&self) -> Result<Vec<Disclosure>, StoreError> {
        self.with(|c| {
            c.prepare(&format!("SELECT {DISCLOSURE_COLUMNS} FROM disclosures ORDER BY rowid DESC"))?
                .query_map([], to_disclosure)?
                .collect()
        })
    }

    fn delete(&self, id: DisclosureId) -> Result<Option<Disclosure>, StoreError> {
        self.atomic(|c| {
            let disclosure = c
                .query_row(
                    &format!("SELECT {DISCLOSURE_COLUMNS} FROM disclosures WHERE id = ?1"),
                    [Id(id.0)],
                    to_disclosure,
                )
                .optional()?;
            c.execute("DELETE FROM disclosures WHERE id = ?1", [Id(id.0)])?;
            Ok(disclosure)
        })
    }

    fn exists_for(&self, approval_id: ApprovalId) -> Result<bool, StoreError> {
        self.with(|c| {
            c.query_row("SELECT count(*) FROM disclosures WHERE approval_id = ?1", [Id(approval_id.0)], |r| {
                r.get::<_, i64>(0)
            })
        })
        .map(|count| count > 0)
    }

    fn set_destination(&self, id: DisclosureId, destination: &str) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute("UPDATE disclosures SET destination = ?1 WHERE id = ?2", params![destination, Id(id.0)])
        })
        .map(drop)
    }
}
