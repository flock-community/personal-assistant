-- The pages of a PDF that hold pictures, as the model is sent them (ADR 0059). Personal Data. They go with their
-- Attachment. A PDF sent before has none.
CREATE TABLE attachment_page_images (
    attachment_id TEXT NOT NULL REFERENCES attachments (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    bytes BLOB NOT NULL,
    PRIMARY KEY (attachment_id, position)
);
