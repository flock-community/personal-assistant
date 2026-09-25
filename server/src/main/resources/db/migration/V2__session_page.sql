-- The page the user sent the Session's first batch from (NOTEBOOK or AUDIT), and the Audit page's title.
ALTER TABLE sessions ADD COLUMN page_kind TEXT CHECK (page_kind IN ('NOTEBOOK', 'AUDIT'));
ALTER TABLE sessions ADD COLUMN page_title TEXT;
