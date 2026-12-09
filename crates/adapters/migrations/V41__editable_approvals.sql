-- ADR 0078: a tool may let the user change the arguments of a request in the Approval. editable says the tool allows
-- it; edited says the user did, so the arguments and their hash are what the user allowed, not what the model wrote.
ALTER TABLE approvals ADD COLUMN editable INTEGER NOT NULL DEFAULT 0;
ALTER TABLE approvals ADD COLUMN edited INTEGER NOT NULL DEFAULT 0;
