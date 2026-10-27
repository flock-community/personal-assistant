-- Each Notebook page as the assistant last wrote it or last read it back from the vault (ADR 0025).
-- source_hash is NULL while the page is due to be written again. from_sources_only is 1 after an Erase or a Correct of a
-- source: content can still hold the wording that is gone, so the next version is written from the sources alone.
CREATE TABLE notebook_pages (
    path TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    content TEXT NOT NULL,
    source_hash TEXT,
    from_sources_only INTEGER NOT NULL DEFAULT 0,
    pending_session_id TEXT,
    pending_message_id TEXT
);

-- The Page sources: the Facts each page was written from. The reference to facts refuses the Erase of a Fact that a
-- page still cites, so Erase must release it first.
CREATE TABLE notebook_page_sources (
    path TEXT NOT NULL REFERENCES notebook_pages (path) ON DELETE CASCADE,
    fact_id TEXT NOT NULL REFERENCES facts (id),
    PRIMARY KEY (path, fact_id)
);

CREATE INDEX notebook_page_sources_fact ON notebook_page_sources (fact_id);
