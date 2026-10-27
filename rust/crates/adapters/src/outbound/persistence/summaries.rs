use pa_application::port::outbound::{StoreError, ThreadSummaryStore};
use pa_domain::model::{FactId, ThreadId, ThreadSummary};
use rusqlite::{Connection, OptionalExtension, params};

use super::SqliteStore;
use super::codec::{Id, fact_id, thread_id};

fn threads_made_from(c: &Connection, fact: FactId) -> rusqlite::Result<Vec<ThreadId>> {
    c.prepare("SELECT thread_id FROM thread_summary_facts WHERE fact_id = ?1")?
        .query_map([Id(fact.0)], |r| r.get::<_, Id>(0).map(thread_id))?
        .collect()
}

// The rows in thread_summary_facts go with it (ON DELETE CASCADE).
fn erase(c: &Connection, thread: ThreadId) -> rusqlite::Result<()> {
    c.execute("DELETE FROM thread_summaries WHERE thread_id = ?1", [Id(thread.0)]).map(drop)
}

impl ThreadSummaryStore for SqliteStore {
    fn find(&self, thread: ThreadId) -> Result<Option<ThreadSummary>, StoreError> {
        self.with(|c| {
            let Some(text) = c
                .query_row("SELECT text FROM thread_summaries WHERE thread_id = ?1", [Id(thread.0)], |r| {
                    r.get::<_, String>(0)
                })
                .optional()?
            else {
                return Ok(None);
            };
            let made_from = c
                .prepare("SELECT fact_id FROM thread_summary_facts WHERE thread_id = ?1 ORDER BY fact_id")?
                .query_map([Id(thread.0)], |r| r.get::<_, Id>(0).map(fact_id))?
                .collect::<rusqlite::Result<_>>()?;
            Ok(Some(ThreadSummary { thread_id: thread, text, made_from }))
        })
    }

    fn save(&self, summary: &ThreadSummary) -> Result<(), StoreError> {
        self.atomic(|c| {
            erase(c, summary.thread_id)?;
            c.execute(
                "INSERT INTO thread_summaries (thread_id, text) VALUES (?1, ?2)",
                params![Id(summary.thread_id.0), summary.text],
            )?;
            for fact in &summary.made_from {
                c.execute(
                    "INSERT OR IGNORE INTO thread_summary_facts (thread_id, fact_id) VALUES (?1, ?2)",
                    params![Id(summary.thread_id.0), Id(fact.0)],
                )?;
            }
            Ok(())
        })
    }

    fn erase(&self, thread: ThreadId) -> Result<(), StoreError> {
        self.with(|c| erase(c, thread))
    }

    fn threads_made_from(&self, fact: FactId) -> Result<Vec<ThreadId>, StoreError> {
        self.with(|c| threads_made_from(c, fact))
    }

    fn erase_made_from(&self, fact: FactId) -> Result<Vec<ThreadId>, StoreError> {
        self.atomic(|c| {
            let threads = threads_made_from(c, fact)?;
            for thread in &threads {
                erase(c, *thread)?;
            }
            Ok(threads)
        })
    }

    fn mark_pending(&self, threads: &[ThreadId]) -> Result<(), StoreError> {
        self.atomic(|c| {
            for thread in threads {
                c.execute(
                    "INSERT OR IGNORE INTO pending_consolidations (thread_id) VALUES (?1)",
                    [Id(thread.0)],
                )?;
            }
            Ok(())
        })
    }

    fn pending(&self) -> Result<Vec<ThreadId>, StoreError> {
        self.with(|c| {
            c.prepare("SELECT thread_id FROM pending_consolidations")?
                .query_map([], |r| r.get::<_, Id>(0).map(thread_id))?
                .collect()
        })
    }

    fn consolidated(&self, thread: ThreadId) -> Result<(), StoreError> {
        self.with(|c| c.execute("DELETE FROM pending_consolidations WHERE thread_id = ?1", [Id(thread.0)]))
            .map(drop)
    }
}
