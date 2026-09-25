-- The Thread summary Consolidation wrote for each Thread. It is never edited, only written again (ADR 0001).
CREATE TABLE thread_summaries (
    thread_id TEXT PRIMARY KEY REFERENCES threads (id),
    text TEXT NOT NULL
);

-- The Facts each Thread summary was written from. The reference to facts refuses the Erase of a Fact while a summary made from it exists.
CREATE TABLE thread_summary_facts (
    thread_id TEXT NOT NULL REFERENCES thread_summaries (thread_id) ON DELETE CASCADE,
    fact_id TEXT NOT NULL REFERENCES facts (id),
    PRIMARY KEY (thread_id, fact_id)
);

CREATE INDEX thread_summary_facts_fact ON thread_summary_facts (fact_id);

-- Threads whose summary is due to be written again, after a close or an Erase, until the write succeeds.
CREATE TABLE pending_consolidations (
    thread_id TEXT PRIMARY KEY REFERENCES threads (id)
);
