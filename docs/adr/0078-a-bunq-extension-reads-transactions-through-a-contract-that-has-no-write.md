# A bunq Extension reads Transactions through a contract that has no write

Proposed. Not yet accepted. The Extension was run against the bunq sandbox on 2026-12-08: the installation, the
device, the session, the signatures both ways, the accounts and the payments behave as written below. Whether a
read-only key exists is still open.

Amends ADR 0046 and ADR 0074.

## Context

- The user banks with bunq and wants the Transactions to stay up to date without downloading files.
- ADR 0046 defines one contract for each kind of data and says a contract is written when its first Extension is built.
- bunq has a public API for its own customers. Checked against the sandbox, except where marked:
  - The user makes an API key in the bunq app. A device registered with no permitted IPs is bound to the address of
    the registration: a second registration of the same key from another address was refused in the sandbox. A device
    registered with `permitted_ips: ["*"]` works from any address.
  - A client registers once: it sends its own RSA public key to make an installation, registers a device with the API
    key, and then opens a session. Requests are signed with the client's private key, and the client checks the
    signature on each response.
  - The payments of an account are read in pages of at most 200, newest first, with `newer_id` and `older_id`. A
    payment id is unique.
  - A notification filter calls back only a public HTTPS address (not checked).
  - The API limits how many requests a client sends in a few seconds (not checked).
  - An API key gives full access to the account, payments included. Whether OAuth or another way gives read-only access
    is open.
  - bunq has a sandbox with test users.
- The backend listens on loopback. Every outbound client is built over an Egress Allowlist (ADR 0031).
- An Extension keeps its secrets in its own storage, and no route returns a value (ADR 0051).

## Decision

The contract for Transactions has reads only:

- the Money accounts at the Connector, each with its id, name, IBAN, currency and current balance;
- the Transactions of one account after a point, with the next point. The answer says when it returns everything.

The contract has no write. No Extension for Transactions can make a payment, move money or change anything at the bank.

The bunq Extension is the crate `extension-bunq`. It implements the contract. It is a Feature that crosses the Custody
Boundary, so it switches on only after the user confirmed what it reaches (ADR 0069). That dialog says that a bunq API key
can make payments, that this Extension has no way to use that access, and that the user can limit the key to the IP
address of this machine.

The Extension keeps the API key, its private key and the session token in its own storage. Its Egress Allowlist holds
only the bunq API host. Apart from the calls that register it and open a session, it sends only GET requests. A test
fails when the crate builds another request.

The user chooses which bunq accounts are kept. Each kept account is a Money account whose Account source is the
Extension. The Transaction key is the bunq payment id. The point is the highest payment id read for each account. A Sync
runs in the background on its own interval, 15 minutes at the start, outside any Session and outside a Round. The first
Sync reads back as far as the user chose, one year at the start. The read is a fixed Lookup: it needs no further Approval
and writes no Disclosure (ADR 0047).

### One way for every bank

bunq is the first bank, not the only one. The core names no bank (a test checks this). Only the Transaction file reader
knows each CSV profile by the bank that writes it (ADR 0074). Everything that is not the bank's own API is shared:

- `MoneySync` runs the Sync of one bank. It keeps the switch, the confirmation and the interval, the accounts kept, the
  last result and the key. It is the same for every bank.
- `BankSyncFeature` is the Feature of one bank. All its text comes from the name the Extension gives. Its fields are the
  API key, the accounts to keep and the interval. Its actions are "Read accounts", "Sync now" and "Forget setup".
- The table `money_extension_settings` holds the switch, the confirmation and the interval of each bank.

To add a bank:

1. Make a crate `extension-<bank>` that implements `MoneyExtension`: `accounts`, `bookings` and, if the crate keeps more
   than the key, `forget`. It builds its client from `Egress` and allows only the bank's host.
2. Add one entry to `shipped` in `crates/app/src/money_extensions.rs`.
3. Add a section `[connectors.<bank>]` to `ConnectorsConfig` and to `config.example.toml`.
4. Add the bank's name to `BANKS` in `crates/app/tests/extension_names.rs`, and the crate's `lib.rs` to the files that
   may open connections in `crates/app/tests/egress.rs`.

## Why

- A contract with no write makes "the assistant cannot move money" a property of the code. It does not depend on what
  the key allows.
- A payment id is the key bunq keeps unique, so a Sync never adds a Transaction twice.
- One allowed host and GET only limit what a fault or an injected instruction can make the backend send.
- The interval is needed because bunq calls back only a public address, as with Todoist (ADR 0047).

## Considered options

- **A contract with writes, as for Tasks.** Rejected. The user asked for help to decide, and a payment made by the
  assistant is an Outward Act with money.
- **bunq's own SDK.** Rejected for now. It brings its own HTTP client, which the Egress Allowlist does not cover.
- **A notification filter instead of an interval.** Rejected. The backend has no public address.
- **Wait for a read-only key.** Open. If the spike finds read-only access, the Extension uses it, and the dialog says so.

## Consequences

- When the user stops keeping an account, its Transactions stay. The account takes Transaction files from then on.
- Erase Everything keeps the kept accounts as setup. The next Sync brings the Transactions back.
- The Extension's tests use recorded answers from the sandbox and the demo mode gets fixture accounts (ADR 0073). No
  test uses a real account.
- A bank with an API is a new crate for the same contract. A bank without one keeps Transaction files (ADR 0074).
- The setting `connectors.bunq.any_address` registers the device for any address. It is off by default. A laptop that
  changes networks needs it, and the key must then be one bunq made for any address.
- The test `bunq_sandbox` runs the Extension against the sandbox when it is given a sandbox key. CI does not run it.
- We open this decision again when bunq offers a read-only key, and when a user asks for a PSD2 aggregator.
