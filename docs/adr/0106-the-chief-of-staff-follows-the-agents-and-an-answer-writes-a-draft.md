# The chief of staff follows the agents, and an answer writes a draft

Builds on ADR 0102 and ADR 0103.

## Context

- A Delegation ends with an answer that can hold a question, or it fails. The user sees this in the Session it was asked
  in or in the Agents view. Work from the Agents view has no Session.
- An agent that hangs keeps the Delegations behind it waiting, for at most an hour.
- An agent works on its own and takes no input. A new run knows nothing of the one before it.
- A Brief goes out only after the user approved its exact text (ADR 0103).
- The port `DecisionSource` lets a part of the assistant put a question on the list of the chief of staff (ADR 0102).
- The steps and the answer of an agent are text that the user did not write.

## Decision

The Delegations are a `DecisionSource`. While the chief of staff is on, it reads them every minute and makes a Matter for
each one that:

- finished. The options are "It is done" and "Give it more work". When the answer ends with a question mark, the title
  says so and the recommended option is "Answer it".
- failed, was interrupted, or did not start when its turn came. The options are "Try again" and "Leave it".
- works, and did not say or do anything for 15 minutes. The options are "Let it work" and "Stop it".

"Answer it", "Give it more work" and "Try again" write a draft Delegation for the same agent and folder. The draft to go
on holds the words of the user, the earlier Brief, the agent's answer and the name of its branch. No answer starts an
agent: the user reads the draft in the Agents view and hands it over there.

Decisions also lists the agents at work, each with its last step. In a chat the model has a
Lookup, `delegations_progress`, that tells how the work is going.

## Why

- The list closes what was answered, so finished work is not forgotten and not asked about twice.
- The program makes these questions from the state of the Delegation. No model call is needed, and a small model cannot
  get them wrong.
- The approval of ADR 0103 stays the only way to an agent, also when the answer of an agent asks for something else.

## Considered options

- **The answer starts the next run.** Rejected. The user would not read the exact Brief before it goes out.
- **Messages to an agent while it works.** Deferred. It needs an open input to the agent, and an Approval and a Disclosure
  for each message.
- **The model judges the work of an agent.** Rejected. The text of the agent could tell it what to conclude.
- **Any Matter can go to an agent.** Deferred. A Matter about a Task or a mail holds more about the user than an agent
  needs.

## Consequences

- Work that the user stopped is not raised. Neither is work that ended more than 14 days before it was first seen.
- A long build or test looks like an agent that hangs. The user can let it work, and is asked again only after a new
  silence.
- A question that is not at the end of the answer is shown as finished work.
- Questions of agents do not count toward the limit of open Matters, as ADR 0102 says for every source.
