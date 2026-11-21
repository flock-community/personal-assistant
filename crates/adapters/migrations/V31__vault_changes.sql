-- ADR 0060: the diff a request for an Approval shows besides its arguments, and where a Vault act put a note (the path
-- of a written note or the path in .trash/). Both are Personal Data, erased with their request or Disclosure.
ALTER TABLE approvals ADD COLUMN diff TEXT;
ALTER TABLE disclosures ADD COLUMN destination TEXT;
