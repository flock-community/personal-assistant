use chrono::{DateTime, Utc};
use pa_application::port::outbound::{FactStore, StoreError};
use pa_domain::model::{Fact, FactId, MessageId, ModelPart, Provenance, RelationId, Subject, ThreadId};
use rusqlite::{OptionalExtension, Row, params, params_from_iter};

use super::SqliteStore;
use super::codec::{
    Id, decode_embedding, decode_instant, encode_embedding, encode_instant, fact_id, message_id, relation_id,
    thread_id,
};
use super::fts::{dutch_stems, english_stems, to_fts_match_query};

const COLUMNS: &str = "facts.id, facts.statement, facts.subject_type, facts.subject_id, facts.provenance, facts.valid_from, facts.valid_to, facts.thread_id, facts.message_id, facts.embedding, facts.part, facts.linked_to";

impl FactStore for SqliteStore {
    fn save(&self, fact: &Fact) -> Result<(), StoreError> {
        let (subject_type, subject_id) = match fact.subject {
            Subject::User => ("USER", None),
            Subject::Relation(id) => ("RELATION", Some(Id(id.0))),
        };
        self.atomic(|c| {
            c.execute(
                "INSERT INTO facts (id, statement, subject_type, subject_id, provenance, valid_from, valid_to, thread_id, message_id, embedding, part, linked_to)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    Id(fact.id.0),
                    fact.statement,
                    subject_type,
                    subject_id,
                    provenance_name(fact.provenance),
                    encode_instant(fact.valid_from),
                    fact.valid_to.map(encode_instant),
                    fact.thread_id.map(|t| Id(t.0)),
                    Id(fact.message_id.0),
                    fact.embedding.as_deref().map(encode_embedding),
                    fact.part.map(part_name),
                    fact.linked_to.map(|id| Id(id.0)),
                ],
            )?;
            c.execute(
                "INSERT INTO facts_fts (id, statement, stems_nl, stems_en) VALUES (?1, ?2, ?3, ?4)",
                params![Id(fact.id.0), fact.statement, dutch_stems(&fact.statement), english_stems(&fact.statement)],
            )?;
            Ok(())
        })
    }

    fn find_by_id(&self, id: FactId) -> Result<Option<Fact>, StoreError> {
        self.with(|c| {
            c.query_row(&format!("SELECT {COLUMNS} FROM facts WHERE id = ?1"), [Id(id.0)], to_fact).optional()
        })
    }

    fn search_by_keyword(&self, query: &str, limit: usize, min_score: f64) -> Result<Vec<Fact>, StoreError> {
        self.keyword_search(query, limit, min_score, CURRENT)
    }

    fn search_by_embedding(
        &self,
        embedding: &[f32],
        limit: usize,
        max_distance: f64,
    ) -> Result<Vec<Fact>, StoreError> {
        self.embedding_search(embedding, limit, max_distance, CURRENT)
    }

    fn search_history_by_keyword(&self, query: &str, limit: usize) -> Result<Vec<Fact>, StoreError> {
        self.keyword_search(query, limit, f64::MIN, HISTORY)
    }

    fn search_history_by_embedding(
        &self,
        embedding: &[f32],
        limit: usize,
        max_distance: f64,
    ) -> Result<Vec<Fact>, StoreError> {
        self.embedding_search(embedding, limit, max_distance, HISTORY)
    }

    fn find_current_without_embedding(&self, limit: usize) -> Result<Vec<Fact>, StoreError> {
        self.query(
            &format!("SELECT {COLUMNS} FROM facts WHERE embedding IS NULL AND valid_to IS NULL ORDER BY valid_from LIMIT ?1"),
            [limit as i64],
        )
    }

    fn set_embedding(&self, id: FactId, embedding: &[f32]) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "UPDATE facts SET embedding = ?1 WHERE id = ?2",
                params![encode_embedding(embedding), Id(id.0)],
            )
        })
        .map(drop)
    }

    fn find_current_by_thread(&self, thread_id: ThreadId, limit: usize) -> Result<Vec<Fact>, StoreError> {
        self.query(
            &format!("SELECT {COLUMNS} FROM facts WHERE thread_id = ?1 AND valid_to IS NULL ORDER BY valid_from DESC LIMIT ?2"),
            params![Id(thread_id.0), limit as i64],
        )
    }

    fn find_current_preferences(&self) -> Result<Vec<Fact>, StoreError> {
        self.query(
            &format!("SELECT {COLUMNS} FROM facts WHERE part = 'PREFERENCE' AND valid_to IS NULL ORDER BY valid_from DESC"),
            [],
        )
    }

    fn find_current_backstory(&self) -> Result<Vec<Fact>, StoreError> {
        self.query(
            &format!(
                "SELECT {COLUMNS} FROM facts WHERE part = 'BACKSTORY' AND provenance != 'INFERRED' AND valid_to IS NULL ORDER BY valid_from DESC"
            ),
            [],
        )
    }

    fn find_current_terms(&self, thread_id: ThreadId) -> Result<Vec<Fact>, StoreError> {
        self.query(
            &format!(
                "SELECT {COLUMNS} FROM facts WHERE part = 'TERM' AND thread_id = ?1 AND valid_to IS NULL ORDER BY valid_from DESC"
            ),
            [Id(thread_id.0)],
        )
    }

    fn find_by_messages(&self, message_ids: &[MessageId]) -> Result<Vec<Fact>, StoreError> {
        if message_ids.is_empty() {
            return Ok(Vec::new());
        }
        let placeholders = vec!["?"; message_ids.len()].join(", ");
        self.query(
            &format!("SELECT {COLUMNS} FROM facts WHERE message_id IN ({placeholders}) ORDER BY valid_from"),
            params_from_iter(message_ids.iter().map(|id| Id(id.0))),
        )
    }

    fn find_by_relations(&self, ids: &[RelationId]) -> Result<Vec<Fact>, StoreError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let placeholders = vec!["?"; ids.len()].join(", ");
        self.query(
            &format!(
                "SELECT {COLUMNS} FROM facts
                 WHERE (subject_type = 'RELATION' AND subject_id IN ({placeholders})) OR linked_to IN ({placeholders})
                 ORDER BY valid_from"
            ),
            params_from_iter(ids.iter().chain(ids).map(|id| Id(id.0))),
        )
    }

    fn find_current_links(&self) -> Result<Vec<Fact>, StoreError> {
        self.query(
            &format!("SELECT {COLUMNS} FROM facts WHERE linked_to IS NOT NULL AND valid_to IS NULL"),
            [],
        )
    }

    fn supersede(&self, id: FactId, at: DateTime<Utc>) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "UPDATE facts SET valid_to = ?1 WHERE id = ?2 AND valid_to IS NULL",
                params![encode_instant(at), Id(id.0)],
            )
        })
        .map(drop)
    }

    fn correct(&self, id: FactId, statement: &str, embedding: Option<&[f32]>) -> Result<(), StoreError> {
        self.atomic(|c| {
            let updated = c.execute(
                "UPDATE facts SET statement = ?1, embedding = ?2 WHERE id = ?3",
                params![statement, embedding.map(encode_embedding), Id(id.0)],
            )?;
            if updated > 0 {
                c.execute(
                    "UPDATE facts_fts SET statement = ?1, stems_nl = ?2, stems_en = ?3 WHERE id = ?4",
                    params![statement, dutch_stems(statement), english_stems(statement), Id(id.0)],
                )?;
            }
            Ok(())
        })
    }

    fn erase(&self, id: FactId) -> Result<(), StoreError> {
        self.atomic(|c| {
            c.execute("DELETE FROM facts WHERE id = ?1", [Id(id.0)])?;
            c.execute("DELETE FROM facts_fts WHERE id = ?1", [Id(id.0)])?;
            Ok(())
        })
    }
}

const CURRENT: &str = "valid_to IS NULL";
const HISTORY: &str = "1";

impl SqliteStore {
    // FTS5's rank is the bm25 score negated: lower is a better match.
    fn keyword_search(
        &self,
        query: &str,
        limit: usize,
        min_score: f64,
        reach: &str,
    ) -> Result<Vec<Fact>, StoreError> {
        let Some(match_query) = to_fts_match_query(query) else { return Ok(Vec::new()) };
        self.query(
            &format!(
                "SELECT {COLUMNS} FROM facts JOIN facts_fts ON facts.id = facts_fts.id
                 WHERE facts_fts MATCH ?1 AND {reach} AND -facts_fts.rank >= ?2
                 ORDER BY facts_fts.rank LIMIT ?3"
            ),
            params![match_query, min_score, limit as i64],
        )
    }

    // The query compares with every embedding in reach; there is no index (ADR 0017).
    fn embedding_search(
        &self,
        embedding: &[f32],
        limit: usize,
        max_distance: f64,
        reach: &str,
    ) -> Result<Vec<Fact>, StoreError> {
        self.query(
            &format!(
                "SELECT {COLUMNS} FROM (SELECT *, vec_distance_cosine(embedding, ?1) AS distance FROM facts
                   WHERE embedding IS NOT NULL AND {reach}) AS facts
                 WHERE distance <= ?2 ORDER BY distance LIMIT ?3"
            ),
            params![encode_embedding(embedding), max_distance, limit as i64],
        )
    }

    fn query(&self, sql: &str, params: impl rusqlite::Params) -> Result<Vec<Fact>, StoreError> {
        self.with(|c| c.prepare(sql)?.query_map(params, to_fact)?.collect())
    }
}

fn provenance_name(provenance: Provenance) -> &'static str {
    match provenance {
        Provenance::Asserted => "ASSERTED",
        Provenance::Inferred => "INFERRED",
        Provenance::Confirmed => "CONFIRMED",
    }
}

fn part_name(part: ModelPart) -> &'static str {
    match part {
        ModelPart::Preference => "PREFERENCE",
        ModelPart::Backstory => "BACKSTORY",
        ModelPart::Term => "TERM",
    }
}

fn unknown(column: usize, value: &str) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        column,
        rusqlite::types::Type::Text,
        format!("unknown value {value}").into(),
    )
}

fn to_fact(row: &Row<'_>) -> rusqlite::Result<Fact> {
    let subject_type: String = row.get(2)?;
    let subject = match subject_type.as_str() {
        "USER" => Subject::User,
        "RELATION" => Subject::Relation(RelationId(row.get::<_, Id>(3)?.0)),
        other => return Err(unknown(2, other)),
    };
    let provenance: String = row.get(4)?;
    let provenance = match provenance.as_str() {
        "ASSERTED" => Provenance::Asserted,
        "INFERRED" => Provenance::Inferred,
        "CONFIRMED" => Provenance::Confirmed,
        other => return Err(unknown(4, other)),
    };
    let part = match row.get::<_, Option<String>>(10)?.as_deref() {
        None => None,
        Some("PREFERENCE") => Some(ModelPart::Preference),
        Some("BACKSTORY") => Some(ModelPart::Backstory),
        Some("TERM") => Some(ModelPart::Term),
        Some(other) => return Err(unknown(10, other)),
    };
    Ok(Fact {
        id: fact_id(row.get(0)?),
        statement: row.get(1)?,
        subject,
        provenance,
        valid_from: decode_instant(row.get(5)?),
        valid_to: row.get::<_, Option<i64>>(6)?.map(decode_instant),
        thread_id: row.get::<_, Option<Id>>(7)?.map(thread_id),
        message_id: message_id(row.get(8)?),
        embedding: row.get::<_, Option<Vec<u8>>>(9)?.as_deref().map(decode_embedding),
        part,
        linked_to: row.get::<_, Option<Id>>(11)?.map(relation_id),
    })
}
