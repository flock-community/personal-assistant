# The user sets the Money stance, and a Round brings Money signals

Proposed. Not yet accepted.

Amends ADR 0040.

## Context

- The user asked the assistant to say "do not buy" when a purchase breaks what is expected, to say "you spend too much
  on groceries", and to take the initiative: "I see you saved 500, you reached your goal".
- The Decide Mode does not choose for the user. Stating an Inference as a fact about the user, or acting on one, is
  Presumptuous.
- A Round reads while the user is idle, writes the Latest developments and leaves the user nothing to answer (ADR 0040).
  A turn reads the current brief next to today's focus.
- A warning that comes every day is noise. The user stops reading it.

## Decision

**Money stance.** The user sets how the assistant speaks about money. It is a Preference, and the user can also set it
on the Finance page:

- **Informative**: the assistant gives the numbers and what follows from them.
- **Coach**: the assistant also says what it would do, and why.
- **Strict**: the assistant says no to a purchase that breaks a Budget, the Room to spend or the day of a Savings goal.

Informative is the default. In every stance the assistant shows the numbers its answer rests on, so the user can
argue with them. The Money stance holds in every Mode. It changes how the assistant answers about money, and not what it
computes.

**Money signal.** A Money signal is one fact about the user's money that the backend computes with a fixed threshold:

- a Budget whose Pace is more than 15% ahead of the month;
- a Budget that is spent;
- a Savings goal reached, or a quarter of it reached;
- an Expected item of more than 10% of the checking balances in the next 7 days, or one that the Room to spend cannot
  cover;
- a Transaction more than three times the usual amount for its counterparty or Category;
- data older than 7 days for an account that a Budget or a Savings goal uses.

A Round reads the open Money signals as a source of its own, with a Watermark. It writes them into the Latest developments
next to the other sources, related to today's focus. The assistant brings a signal up in the next conversation, once.
A signal that the brief carried is not carried again until it changes. The user can mute each kind of signal on the
Finance page. The money source of a Round is off until the user switches it on.

A Money signal reaches the user only in a conversation. The assistant sends no notification.

## Why

- The user chooses how hard the assistant pushes, so a "do not buy" is what the user asked for and is not Presumptuous.
- The numbers next to every answer keep the assistant Attuned in every stance.
- Fixed thresholds in the backend make a signal the same each time, and testable. The model only words it.
- One mention for each signal, and a mute for each kind, keep the signals worth reading. A reached goal is a signal as
  much as an overspent Budget.
- Through the Latest developments, the initiative reaches the user in the conversation the user has anyway, as ADR 0040
  asks.

## Considered options

- **The assistant always says no to a purchase that breaks a Budget.** Rejected. It chooses for the user without being
  asked to.
- **The model decides from the Transactions what is worth saying.** Rejected. Its findings would change from Round to
  Round and could not be tested.
- **A push notification on the phone for a signal.** Rejected for now. ADR 0040 keeps a Round from leaving the user
  something to answer, and a notification is an interruption the user did not ask for. We open this in its own ADR
  when the user asks for it.

## Consequences

- A Round gets a money source and its Watermark. ADR 0040 names the sources a Round reads; this adds one.
- The System Framing gets the three stances. The evaluation set gets cases for each stance and for a purchase that
  breaks a Budget.
- The thresholds are Harness Settings with the values above as defaults.
- A signal that comes from Transaction text (an unusual payment) carries the counterparty name. The brief then counts as
  Connector content in that turn, as the mail source does.
