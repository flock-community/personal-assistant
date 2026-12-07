# The user keeps a Manual account as dated Balance entries

Proposed. Not yet accepted.

Amends ADR 0074.

## Context

- The user has money that no file or Extension shows: "I have 2000 euro on a savings account somewhere else", "I have
  3000 in investments". The assistant needs these to put a purchase in perspective and to compute the Net worth.
- An amount is true on a day. An investment changes with the market. An amount the user gave months ago can be wrong
  today.
- The user says such amounts in a Session. Extraction makes a Fact of what the user says, in every Mode (ADR 0042).
- A Fact that is Backstory is in every turn. An amount of money in every turn shows the user's money in conversations
  about other things.
- The model can misread a Message. A wrong amount in the user's figures skews every answer about money.
- A turn can hold text that someone else wrote, such as a mail or a Transaction description (ADR 0065).

## Decision

A **Manual account** is a Money account whose Account source is the user (ADR 0074). It has no Transactions. It has
**Balance entries**: an amount in minor units, a currency, the day it is true on, and an approximate mark. A new entry
never replaces an old one. The current balance is the entry with the latest day.

The user adds a Manual account and its entries on the Finance page.

In a Session the model can offer a new Balance entry with the tool `propose_balance`. The client shows the account, the
amount, the day and the approximate mark, and the user confirms or refuses. Only a confirmed entry is stored. The model
offers one when the user states an amount for an account. It never offers one in a turn that holds Connector content.
The model cannot make a Manual account; it can name one the user has not made yet, and the client offers to make it.

The Money accounts are the assistant's source for amounts. Context Assembly never reads an amount from a Fact. Extraction
still makes Facts of what the user says about money, and the System Framing says that an amount in a Fact can be out of
date and that the tools give the current one. Extraction never files an amount of money as Backstory.

An answer that uses a balance says the day it is from, and says "about" for an approximate one. A balance older than 90
days is marked stale.

## Why

- Dated entries keep a history, so the assistant can show growth and the user can see when a value was last given.
- A confirmed entry keeps a misread Message out of the user's figures. A confirmation is less work for the user than
  the form.
- One source for amounts means a Fact and a Money account cannot give two answers.
- Amounts out of Backstory keep money out of the turns where the user does not ask about it.

## Considered options

- **The model writes Balance entries without a confirmation.** Rejected. A misread amount changes every answer about
  money, and the user does not see it happen.
- **Amounts only as Facts.** Rejected. A Fact has no currency, no kind of account and no history the backend can add up.
- **One balance for each account, replaced when it changes.** Rejected. It loses the history that growth and the
  yearly Dutch box 3 figure need.
- **Fetch the value of investments from a market data service.** Rejected for now. It sends what the user holds to a
  third party.

## Consequences

- A new table for Balance entries.
- `propose_balance` is a write to the local store and needs a confirmation in a control the model cannot trigger, as a
  Vault change needs an Approval (ADR 0064). It sends nothing outside the Custody Boundary and writes no Disclosure.
- The Extraction prompt and the System Framing change. The evaluation set gets cases for a Message with an amount.
- A Money account fed by a file or an Extension gets its balance from the newest Transaction that carries one, or from
  the balance the Extension reads.
- A shared account (with a Relation) is not modelled yet. We open this when the user asks for their share.
- Amounts in another currency are not converted. The Net worth then lists them apart.
