# A Message carries its Mode, and a Session takes the Mode of its last Message

Amended by ADR 0043: each Mode is now a Stance in the System Framing, and the user manages the Modes. The Mode line
and the per-Message instructions below are gone.

## Context

- The assistant had one switch: Braindump, a flag on a Message from the user (`braindump`). Without the flag, the
  assistant spars.
- The user wants more Modes: Answer, Plan, Decide and Reflect. A flag holds two states.
- The client held the switch in memory. A reload switched it off, and a Session did not remember it.
- The composer showed "Mode: sparring" from the switch alone. The model may infer Braindump from a Message, so the line
  could name a Mode the reply did not use.
- The client writes a Message to the Capture Buffer before the backend sees it (ADR 0010). A Session may not exist on
  the backend yet when the user writes in it: the backend mints it from the first batch (ADR 0011).
- The System Framing has a cap of 950 tokens. The framing outside an Onboarding Session is close to it. It must stay
  the same between turns, so the cached prefix is reused (ADR 0018).
- A Voice note is a Braindump (ADR 0056). Its transcript is stored in a Session of its own.

## Decision

Every Message from the user carries one Mode: `SPARRING`, `BRAINDUMP`, `ANSWER`, `PLAN`, `DECIDE` or `REFLECT`. On the
wire the field is `mode`; absent means `SPARRING`. The store keeps it in a column of the message row. Messages stored
with the old flag become `BRAINDUMP`.

A Session's Mode is the Mode of its last Message from the user. A new Session starts in Sparring. The transcript of a
Voice note is a `BRAINDUMP` Message, so its Session starts in Braindump. When the user switches the Mode before they
write, the client holds the switch for that Session until the next Message carries it.

A current Message in a Mode other than Sparring is led by a Mode line, for example `Mode: Plan`. Except for Braindump,
the line is followed by that Mode's instructions. The Braindump instructions stay in the System Framing, because the
model may still infer Braindump from a Message sent in Sparring.

## Why

- The backend stores what the user chose, with the Message. The Mode survives a reload and a second device, and the
  conversation shows where it changed.
- A Session needs no new endpoint or row: its Mode is read from its Messages. A switch works offline, because it waits
  in the client like a capture.
- The instructions of four Modes do not fit under the framing cap. In the current Message they cost tokens only when
  the user uses the Mode, and the framing stays the same between turns.

## Considered options

- **A Mode column on the Session, set by its own endpoint.** Rejected. A Session the client has not sent yet has no id
  on the backend, so the switch must wait in the client anyway. A Message then needs the Mode as well, to show it.
- **All Mode instructions in the System Framing.** Rejected. It exceeds the 950-token cap.
- **The model chooses the Mode, and the client shows its choice.** Not decided. It needs the model to state the Mode it
  used. The user deferred the decision.

## Consequences

- The `braindump` field leaves the session contract. The client maps a capture buffered with `braindump` to
  `BRAINDUMP` before it sends it.
- A Message in Plan, Decide, Answer or Reflect makes its turn longer by the size of the instructions.
- The composer has no Braindump button. The prompt symbol shows the Mode and opens the Mode menu.
- Open this decision again when the model may choose a Mode itself, or when a Mode must apply to a Session that has no
  Message from the user.
