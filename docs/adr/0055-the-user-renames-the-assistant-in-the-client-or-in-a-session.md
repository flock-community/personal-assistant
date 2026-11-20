# The user renames the assistant in the client or in a Session

## Context

- The assistant's name was the constant "Milo". The System Framing, the Onboarding opening Message and every client
  showed it.
- The Onboarding spec offers the user another name, and Extraction files "call the assistant Sam" as a Preference
  (`docs/spec/onboarding.md`). A Preference is a Statement in the user's words. No code reads a name back out of it.
- The System Framing stays the same between turns (ADR 0018). A name that changes between two turns changes the
  framing once.
- The sparring model may call tools (ADR 0021). A Connector tool goes through the outbound port with an Approval
  (ADR 0020). A rename sends nothing outside the machine.

## Decision

The backend stores one name for the assistant, in its own table outside Recall. Until the user gives one, the name is
`assistant.name` from the configuration, by default "Milo". The user renames the assistant in the settings of any
client (`PUT /assistant/name`, the `/name` command in the terminal client) or asks the assistant in a Session. For the
second, the model is offered a `rename_assistant` tool in every turn. The tool is not a Connector: it asks for no
Approval and makes no Disclosure. While the turn holds Connector content, the tool refuses and changes nothing. The
System Framing and the next Onboarding opening use the name from the next turn on. The clients read the name from
`GET /assistant` when they start and after each reply.

## Why

- One stored value is the name every surface shows. A Preference holds the user's words, and parsing a name out of a
  Statement would be an Inference.
- The tool lets the user rename the assistant the way they talk to it, without a client control.
- Connector content can be written by others (ADR 0020). A refusal while it is in the turn keeps an email from renaming
  the assistant.
- A name is 1 to 40 characters on one line. It goes into the System Framing, so it cannot carry an instruction on a
  line of its own.

## Considered options

- **Read the name from the newest Preference about it.** Rejected. It needs a model call or a parser over Statements
  to find the name, and a wrong reading renames the assistant without the user asking.
- **Configuration only.** Rejected. The user would edit a file and restart the backend to rename the assistant.
- **A Connector for the rename.** Rejected. Every rename would ask for an Approval, and a Disclosure would record a call
  that left nothing.

## Consequences

- Messages already written keep the name they were written with, the Onboarding opening included.
- The Extraction still files a rename the user says as a Preference. Recall then holds the name twice, in the user's
  words and in the stored value.
- The model is offered one tool even without a Connector.
- The stored name is not in the Audit Export and Erase does not reach it. The user changes it by renaming.

This ADR was numbered 0035 until 2026-11-20. The comment in `V11__assistant_name.sql` still says 0035, because merged
migrations are not edited (ADR 0016).
