# Budgets, Savings goals and Expected items give the Room to spend, which the backend computes

Proposed. Not yet accepted.

## Context

- The user wants to limit spending, to ask about a purchase and have it put in perspective, to hear "we expect this
  and that next week, do not buy", "you spend too much on groceries" and "you saved 500, you reached your goal".
- These need the Transactions (ADR 0074) and the balances (ADR 0075). They also need what the user plans: limits,
  goals and payments that are still to come.
- A bank names no category for most Transactions.
- A model adds numbers unreliably. A local model calls tools unreliably, and a reply schema that the engine enforces
  works (ADR 0005, ADR 0021).
- The Decide Mode sets out the options and their costs and does not choose for the user.

## Decision

**Category.** Each Transaction has at most one Category. The assistant ships a short list (groceries, eating out,
transport, housing, utilities, insurance, health, subscriptions, shopping, leisure, income, savings, transfers) and the
user adds, renames and retires Categories. A **Category rule** gives a Category to every Transaction that matches a
counterparty IBAN, a counterparty name or a word in the description. When the user sets the Category of one
Transaction, the client offers a rule for its counterparty. The model can suggest a Category for a Transaction with no
rule. The user confirms each suggestion. A transfer between two of the user's own Money accounts is a transfer and no
spending.

**Budget.** A Budget is a limit in minor units for one Category in a calendar month. The Budget status is what was
spent, the limit, and the Pace: what was spent compared with the share of the month that has passed.

**Savings goal.** A Savings goal has a name, a target amount, an optional day, and the Money accounts that count
towards it. Its progress is the sum of their current balances, or the growth since the goal was made when the user
chooses that.

**Expected item.** An Expected item is an amount the user expects to pay or receive on a day, once or repeating
monthly. It comes from the user on the Finance page or from a Recurring payment the user confirmed. The backend finds a
**Recurring payment** in the Transactions: the same counterparty and about the same amount at about the same day of the
month, three times or more. The user confirms each one before it becomes an Expected item. The model can offer an
Expected item that the user names in a Session; the user confirms it as in ADR 0075.

**Room to spend.** The backend computes the Room to spend up to the next expected income: the balances of the checking
accounts, minus the Expected items that go out before it, minus what the Savings goals with a day need each month. It
lists each part.

**Tools.** The model gets these tools, which read the local store and compute in the backend: `transactions_search`,
`spending_summary` (by Category or counterparty, for a period), `budget_status`, `goal_progress`, `room_to_spend`,
`expected_items`, `net_worth` and `afford`. `afford` takes an amount and an optional Category and answers the Room to
spend after it, the Budget status after it, and the delay it gives each Savings goal. Every answer carries the numbers it
was computed from and the freshness of the data.

## Why

- The user decides the limits, the goals and what is expected. The assistant only computes what follows from them.
- Rules make a Category the same every time. A suggestion the user confirms adds what the rules miss without a wrong
  Category entering the figures.
- The Pace makes "too much on groceries" mean the same on the 5th and on the 28th of the month.
- A Recurring payment the user confirmed lets the Room to spend see rent and insurance before they are paid.
- Numbers from the backend are exact. The model explains them and can show its sources (Attuned).

## Considered options

- **The model categorises every Transaction.** Rejected. Thousands of calls, and a Category can change between two
  answers.
- **Budgets by week or by year.** Rejected for now. A month matches salary and most bills. We open this when the user
  asks.
- **A Recurring payment becomes an Expected item at once.** Rejected. A refund or a one-time repeat would change the
  Room to spend without the user knowing.
- **The model computes the Room to spend from a list of Transactions.** Rejected. Its arithmetic is unreliable.

## Consequences

- New tables for Categories, Category rules, Budgets, Savings goals and Expected items.
- The Finance page shows the Budgets, the Savings goals, the Expected items and the Recurring payments to confirm.
- The Decide Mode can call `afford`. Plan can call `room_to_spend`.
- A Category, a Budget, a Savings goal and an Expected item are setup. Erase Everything keeps them, as it keeps the
  kept projects (ADR 0047). The user removes them on the Finance page.
- How strongly the assistant speaks about a purchase follows ADR 0077.
