-- The Tasks and mails a call touched or listed, as a JSON list of { kind, id, title }, for the client to link under the
-- reply (ADR 0071). A mail's subject is Connector content: whatever blanks result blanks links too.
ALTER TABLE connector_exchanges ADD COLUMN links TEXT NOT NULL DEFAULT '[]';
