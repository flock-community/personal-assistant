use std::collections::HashMap;

use pa_application::port::outbound::{PageSources, PendingEdit, StoreError, WrittenPage};
use pa_domain::model::{FactId, SessionId};
use rusqlite::params;

use super::SqliteStore;
use super::codec::{Id, fact_id, message_id};

impl PageSources for SqliteStore {
    fn all(&self) -> Result<Vec<WrittenPage>, StoreError> {
        self.with(|c| {
            let mut sources: HashMap<String, Vec<FactId>> = HashMap::new();
            let rows: Vec<(String, Id)> = c
                .prepare("SELECT path, fact_id FROM notebook_page_sources ORDER BY fact_id")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            for (path, id) in rows {
                sources.entry(path).or_default().push(fact_id(id));
            }
            c.prepare(
                "SELECT path, title, content, source_hash, from_sources_only, pending_session_id, pending_message_id
                 FROM notebook_pages ORDER BY path",
            )?
            .query_map([], |r| {
                let path: String = r.get(0)?;
                let pending_session: Option<String> = r.get(5)?;
                let pending_message: Option<Id> = r.get(6)?;
                Ok(WrittenPage {
                    sources: sources.get(&path).cloned().unwrap_or_default(),
                    title: r.get(1)?,
                    content: r.get(2)?,
                    source_hash: r.get(3)?,
                    from_sources_only: r.get::<_, i64>(4)? == 1,
                    pending_edit: pending_session.zip(pending_message).map(|(session, message)| PendingEdit {
                        session_id: SessionId(session),
                        message_id: message_id(message),
                    }),
                    path,
                })
            })?
            .collect()
        })
    }

    fn save(&self, page: &WrittenPage) -> Result<(), StoreError> {
        self.atomic(|c| {
            c.execute("DELETE FROM notebook_pages WHERE path = ?1", [&page.path])?;
            c.execute(
                "INSERT INTO notebook_pages (path, title, content, source_hash, from_sources_only, pending_session_id, pending_message_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    page.path,
                    page.title,
                    page.content,
                    page.source_hash,
                    page.from_sources_only,
                    page.pending_edit.as_ref().map(|e| &e.session_id.0),
                    page.pending_edit.as_ref().map(|e| Id(e.message_id.0)),
                ],
            )?;
            let mut seen = Vec::new();
            for source in &page.sources {
                if !seen.contains(source) {
                    seen.push(*source);
                    c.execute(
                        "INSERT INTO notebook_page_sources (path, fact_id) VALUES (?1, ?2)",
                        params![page.path, Id(source.0)],
                    )?;
                }
            }
            Ok(())
        })
    }

    // The rows in notebook_page_sources go with it (ON DELETE CASCADE).
    fn delete(&self, path: &str) -> Result<(), StoreError> {
        self.with(|c| c.execute("DELETE FROM notebook_pages WHERE path = ?1", [path])).map(drop)
    }

    fn citing(&self, fact: FactId) -> Result<Vec<String>, StoreError> {
        self.with(|c| {
            c.prepare("SELECT path FROM notebook_page_sources WHERE fact_id = ?1 ORDER BY path")?
                .query_map([Id(fact.0)], |r| r.get(0))?
                .collect()
        })
    }

    fn release(&self, fact_ids: &[FactId]) -> Result<Vec<String>, StoreError> {
        let mut paths: Vec<String> = Vec::new();
        for id in fact_ids {
            for path in self.citing(*id)? {
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
        }
        self.atomic(|c| {
            for id in fact_ids {
                c.execute("DELETE FROM notebook_page_sources WHERE fact_id = ?1", [Id(id.0)])?;
            }
            for path in &paths {
                c.execute(
                    "UPDATE notebook_pages SET source_hash = NULL, from_sources_only = 1 WHERE path = ?1",
                    [path],
                )?;
            }
            Ok(())
        })?;
        Ok(paths)
    }
}
