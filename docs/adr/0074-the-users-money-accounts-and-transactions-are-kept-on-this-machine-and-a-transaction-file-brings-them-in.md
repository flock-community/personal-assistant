# The user's Money accounts and Transactions are kept on this machine, and a Transaction file brings them in

Proposed. Not yet accepted.

## Context

- The user wants the assistant to help with money: to put a purchase in perspective, to warn when a category of
  spending runs ahead, and to say when a Savings goal is reached. The assistant needs the user's Transactions for this.
- The user banks with bunq. Other users bank with ING, ABN AMRO, Rabobank, Triodos, ASN and others. Each bank lets the
  user download the Transactions of an account as a file.
- Most banks in the EU export CAMT.053, an ISO 20022 XML format. Each entry carries a reference that the bank gives it.
  Many banks also export MT940 and a CSV of their own design. A CSV has no common columns and often no reference.
- Few banks give a private customer an API. bunq does (ADR 0078). Under PSD2, other banks open their API only to
  licensed third parties.
- The database is encrypted at rest (ADR 0030). Erase Everything removes Personal Data and keeps the user's setup
  (ADR 0041).
- The Tasks at a Connector are kept as a local copy, and the model reads the local copy (ADR 0047).
- A Transaction's description and counterparty name are text written by someone other than the user. They can hold
  instructions to the model.
- A model adds numbers unreliably.

## Decision

The assistant keeps the user's Money accounts and their Transactions in the encrypted database. They are Personal
Data. They are not Facts: no Transaction enters Recall, the Notebook or Backstory.

**Money account.** A Money account has a name, a kind, a currency, an optional IBAN and an optional bank name. The kind
is one of checking, savings, investments, pension, crypto, property, loan, mortgage or credit card. A loan, a mortgage
and a credit card hold debt, and their balance counts as negative in the Net worth.

**Account source.** Each Money account has exactly one Account source: Transaction files, an Extension (ADR 0078), or
the user (a Manual account, ADR 0075). The source is fixed when the account is made. A Transaction file or an
Extension adds Transactions only to an account whose source it is. The user can change the source of an account. The
Transactions stay, and the client says that a Transaction from the new source can be a second copy of one already
kept.

**Transaction.** A Transaction belongs to one Money account. It has a booking date, an optional value date, an amount
in minor units (cents) as a signed integer, a currency, an optional counterparty name and IBAN, a description, an
optional kind as the bank names it, an optional balance after it, and a Transaction key. Floats are never used for an
amount.

**Transaction key.** A Transaction key is unique within a Money account. The store refuses a second Transaction with the
same key, and a refused one is counted as already kept. The key is:

- for a CAMT.053 entry, the bank's reference for the entry (`AcctSvcrRef`), or else its entry reference (`NtryRef`);
- for an Extension, the id that the bank gives the Transaction;
- otherwise, a hash of the account, the booking date, the amount, the currency, the counterparty IBAN and the
  description, with the number of earlier Transactions in the same file that have the same hash. Two equal payments on
  one day keep two keys, and a second import of the same days adds nothing.

**Transaction file.** The user drops a Transaction file on the Finance page, or picks one, and names the Money account it
belongs to. A file that names an IBAN is matched to the account with that IBAN, and the user confirms the match. The
backend detects the format from the bytes. The first readers are CAMT.053 and the CSVs of bunq, ING and Rabobank. Then MT940
and the CSV of ABN AMRO follow. A CSV reader is a CSV profile: a description of the columns, the date format and the
decimal sign of one bank. A new bank needs a new profile in the list `PROFILES`, and no new code. A test
checks that no file matches two profiles. The import is one transaction in the
database: it adds every new Transaction, or none. The answer says how many Transactions were added, how many were kept
already, and the first and last booking dates. The file is not stored.

**Freshness.** Each Money account records when its newest data arrived. Every answer the assistant gives from the
Transactions says how fresh they are.

**The model.** The model reads Transactions only through tools that read the local store, such as
`transactions_search` and `spending_summary` (ADR 0076). The backend computes every sum, average and difference. A
tool result that holds a description or a counterparty name is Connector content in that turn (ADR 0065).

## Why

- A file needs no network, no key and no third party. Every bank can make one. It lets the store and the Transaction keys
  be proved before an API depends on them.
- One Account source for each account means one Transaction never arrives twice under two keys.
- The bank's reference is the key the bank itself keeps unique. The hash with a count is the only key a CSV without a
  reference allows, and it keeps two equal payments apart.
- Integer minor units add up exactly.
- Transactions in Recall would put the user's spending into turns about other things, and every payment would become a
  Fact for Extraction to handle. A store of its own keeps money where the user asks about it.

## Considered options

- **Transactions as Facts in Recall.** Rejected. Thousands of rows would crowd Recall, and an amount needs arithmetic,
  not retrieval.
- **A PSD2 aggregator from the start.** Rejected for now. A third party would hold the user's Transactions. It needs its
  own decision.
- **Match a Transaction from two sources by date, amount and counterparty.** Rejected. Two payments can match, and a
  wrong match deletes a real payment.
- **Keep the uploaded file.** Rejected. The Transactions hold what is needed. A stored file is a second copy to erase.

## Consequences

- New tables for Money accounts and Transactions, with a unique index on the account and the Transaction key.
- Erase Everything removes every Transaction and every Balance entry (ADR 0075), and the Money accounts whose source is
  Transaction files or the user. A Money account whose source is an Extension is setup: it stays, and its next Sync
  brings its Transactions back. The user drops the files again for the others.
- "Remove its data" of the Finance Feature removes the same rows (ADR 0069).
- The Features page gets a file field, or the Finance page gets its own drop area. ADR 0069 prefers a new field kind.
- The Audit Export lists the Money accounts and their Transactions.
- A CSV profile can break when a bank changes its export. The reader then refuses the file and names the column it
  missed.
- We open the question of a PSD2 aggregator again when a user needs automatic data from a bank without an API.
