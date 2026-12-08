-- The user's Money accounts and their Transactions (ADR 0074). Both are Personal Data and never Facts. An amount is a
-- signed integer in minor units. A Transaction key is unique within its account: a second booking with a kept key is
-- not added.
CREATE TABLE money_accounts (
    id           TEXT PRIMARY KEY,
    name         TEXT    NOT NULL,
    kind         TEXT    NOT NULL,
    currency     TEXT    NOT NULL,
    iban         TEXT UNIQUE,
    bank         TEXT,
    -- files, user, or extension:<id>
    source       TEXT    NOT NULL,
    data_arrived INTEGER,
    position     INTEGER NOT NULL
);

CREATE TABLE money_transactions (
    account_id          TEXT    NOT NULL REFERENCES money_accounts (id),
    key                 TEXT    NOT NULL,
    booked              TEXT    NOT NULL,
    value_date          TEXT,
    amount_cents        INTEGER NOT NULL,
    currency            TEXT    NOT NULL,
    counterparty_name   TEXT,
    counterparty_iban   TEXT,
    description         TEXT    NOT NULL,
    kind                TEXT,
    balance_after_cents INTEGER,
    bank_reference      TEXT,
    PRIMARY KEY (account_id, key)
);
CREATE INDEX money_transactions_by_day ON money_transactions (account_id, booked);
