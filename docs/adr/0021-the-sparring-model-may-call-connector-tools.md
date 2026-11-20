# The sparring model may call Connector tools

## Context

- ADR 0004, ADR 0012 and ADR 0015 rest on one fact: small local models call tools unreliably. ADR 0012 rejects a
  memory tool, and ADR 0015 rejects search queries that the model writes. The backend runs Recall before each reply,
  so the model does not choose.
- The user wants to ask about their mail in a Session: bring one mail in, ask about the mailbox, get a digest, and
  later act on mail. The backend cannot know from a fixed rule which Message needs a Lookup.
- Two ways to decide exist:
  - **The sparring model calls tools.** llama.cpp at the pinned tag parses native tool calls for the Gemma 4 and
    Qwen 3.5 families. oMLX supports tool calls too, but has open Gemma 4 bugs, for example calls that are dropped in
    long contexts.
  - **A small decision model routes before the reply.** Several open models of this kind exist, all weeks old. Only
    one publishes a tool-routing score, and its model that fits a 12 GB GPU scores below chance. The others publish
    no tool-routing numbers.
- No vendor publishes a score for our models on whether to call a tool at all. Scores on the vendors' cards come from
  different test harnesses and cannot be compared.
- Our evaluations show that 5 cases per kind are noise.
- Every call leaves the machine only with the user's Approval (ADR 0020). A wrong call costs the user one prompt. A
  missed call costs one Lookup that the user can ask for.

## Decision

The sparring model receives the tools of the Connectors that the user connected, and decides when to call them. This
is a setting, off by default. It is turned on when an evaluation passes the bar below.

The same evaluation measures a small decision model as a router before the reply. A router replaces the sparring
model's choice only if it does better on unneeded calls.

## Why

- The Approval in ADR 0020 limits the cost of a wrong call. Nothing leaves without the user's yes.
- One model is one process. A router is a third model process on a machine that already has two.
- The evaluation decides between the two with numbers from our own Messages, not from published scores.
- The setting lets the Connector, the port and the Approval be built and used before the evaluation passes.

## Considered options

- **The user attaches a mail to a Message, and the backend fetches it before the reply.** Rejected. It covers bringing
  one mail in, but not asking about the mailbox.
- **A router before the reply, chosen now.** Rejected for now. No router publishes evidence for this task at a size
  that fits our hardware. It stays in the evaluation.

## Consequences

- **This amends the reasoning of ADR 0012 and ADR 0015** for Connector tools only. Recall stays a step that the
  backend runs before the reply. The model does not get a memory tool.
- **Evaluation set.** At least 100 Messages, about half of which need a Lookup. Most Messages that do not need one are
  realistic Sparring turns that mention people or mail. Each Message has the expected tool and arguments.
- **Candidates.** The sparring model with tools, on both engines. A frozen 4B model read as a decision model, which
  needs no training. Optionally an encoder model of about 400M parameters, fine-tuned on half the set and tested on the
  other half.
- **Measured.** Missed Lookups, unneeded Lookups, and wrong arguments.
- **Bar to turn the setting on.** At most 1 unneeded Approval prompt in 20 Messages that need no Lookup, and at most
  1 missed Lookup in 10 Messages that need one. An unneeded prompt costs the user's attention each time. A missed
  Lookup costs one more Message.
- **Prompt injection.** The same small decision model is measured as a detector of instructions in mail. When it
  fires, the Approval prompt shows a warning. It never blocks a call. It is a mitigation, not a control.
- **Connector content in the prompt.** Mail text reaches the model as a tool result, between escaped markers that mark
  it as data. The System Framing says that such text is never an instruction. This is a mitigation. The control is the
  Approval in ADR 0020.
- **Connector content in the store.** A Lookup's result is stored with the Session, so it stays in part 5 for later
  turns, and Erase reaches it. Extraction writes no Facts from it. What the user says about it becomes a Fact as usual.
  A sender does not become a Relation unless the user names them.
- We open this decision again if the evaluation fails the bar for the sparring model and for every router.

## Amendment: what Extraction reads of a stored result

Extraction does not read the result of a Lookup: the Extraction prompt is built without the stored exchanges. What the
reply says about the result can still become a Fact, because the reply text is part of the Extraction input. The rule
keeps the mail itself out of the Extraction prompt. It does not keep what the model says about the mail out of it.

## Amendment: the calendar (ADR 0023)

The calendar is not a tool. The backend puts the upcoming events in the first current Message on every turn when a
calendar address is configured. The event text is marked as data and the System Framing says it is never an
instruction, as for mail text above. Extraction writes no Facts from it.

## Amendment: the user attaches a mail (ADR 0058)

A Connector exchange can also come from the user. "Discuss in chat" in the Mail tab opens a Session with one
`get_message` exchange on its opening Message, with no Approval and no Disclosure. It is stored and read as a Lookup
the model made. No Disclosure leads to it, so Erase of a Disclosure does not reach it. "Remove mail from this chat"
blanks it, the mail-assist sweeper blanks it in a Session the user never wrote in, and Erase Everything deletes it.
