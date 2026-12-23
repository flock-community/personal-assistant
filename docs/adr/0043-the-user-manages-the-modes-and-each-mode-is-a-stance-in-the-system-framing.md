# The user manages the Modes, and each Mode is a Stance in the System Framing

Amends ADR 0042.

## Context

- ADR 0042 put a Mode line, and for four Modes their instructions, at the start of a current Message. The System
  Framing kept the Sparring Stance, "You spar: …", so a Message in Reflect carried two Stances that disagree. A small
  local model often keeps to the System Framing.
- Braindump was the exception: its instructions sat in the System Framing, the others' in the Message.
- A Session keeps its Mode until the user switches (ADR 0042), so a switch is rare within a Session.
- The engine reuses the cached prompt prefix up to the first changed token (ADR 0018). The System Framing is the start
  of that prefix.
- The user wants to change what each Mode tells the model, add Modes of their own, and take out the ones they do not
  use.
- Messages store the Mode they were sent in, and the conversation shows it where it changed.
- The server has no authentication; every page of a trusted origin can call every route (ADR 0036).

## Decision

**A Mode is a Stance.** The System Framing holds the Stance of the Mode the batch was sent in, in place of the Sparring
one: `**Stance.** {prompt}`. A current Message carries no Mode line. ADR 0090 repeats a Stance the user wrote after the
last current Message. The Sparring Stance adds one sentence so the model
still lists loose thoughts back when the user sends them in Sparring. The Onboarding Session always holds the short
Sparring Stance: its instructions leave no room under the framing cap for a longer one.

**The user manages the Modes** on the settings page, saved apart from the Harness Settings in the tables `modes` and
`mode_defaults`. Each Mode has an id, a name, a symbol, a description, a slash command and a prompt.

- **Built-in Modes** keep their codes as ids (`SPARRING`, `PLAN`, …). The user may change every field and reset it to
  what it comes with. Every built-in stays in the catalog; a later version's new built-in is added at the end.
- **Added Modes** get an id the client mints: lowercase letters, digits and dashes.
- **Retired, never deleted.** A Mode leaves the menu when the user retires it. Messages keep it, and the conversation
  still names it. A Session whose Mode is retired continues in the default for a new Session. The user can restore it.
  On the settings page each Mode has a checkbox for the menu: unticked is retired.
- **Off at first.** Only Sparring and Braindump, the defaults for a new Session and a Voice note, start in the menu.
  Answer, Plan, Decide and Reflect start retired, and V47 retired them in a catalog stored before, unless one was a
  default: the stored catalog never said the user wanted them.
- **Defaults.** The user chooses the Mode a new Session starts in and the Mode a Voice note starts in. A default cannot
  be retired, so at least one Mode stays in the menu. Any Mode, built-in or not, may be retired while another stays:
  on the settings page, unticking a default passes it to the first ticked Mode, and the last ticked Mode cannot be
  unticked.
- **API.** `GET /modes` returns the catalog in menu order and, for a built-in, what it comes with. `PUT /modes` saves
  every Mode at once, or none: a refusal is 400 `invalid-fields` naming the field, such as `modes[2].command`.
- **Validation.** Name 1 to 24 characters on one line and unique; symbol 1 or 2 characters; description at most 80;
  command 1 to 20 lowercase letters, not `erase`, unique among the Modes in the menu; prompt 1 to 2000 characters that
  keep the System Framing under its cap, a cap a retired Mode's prompt is not held to, since it is never a Stance.
  `promptLimit` in the catalog is the longest prompt that fits now. No Mode in the stored catalog may be left out.
- **Never refused for its Mode.** A Message sent without a Mode, or in one the catalog does not know, is stored in the
  default for a new Session. A capture buffered on a device with an older catalog is not lost.
- **Erase Everything** keeps the Modes: they are the user's setup, like the Harness Settings and the assistant's name.
- No model tool reads or changes the Modes.

## Why

- One Stance at a time: the model is not told to spar and not to spar in the same prompt.
- The Stance changes only when the Mode does. A Session pays one full reprocess at a switch and reuses the cache after
  it, as ADR 0018 wants within a Mode.
- The Stance replaces the Sparring one, so a Mode's prompt costs what the Sparring Stance and the Braindump paragraph
  cost before. Every built-in Stance fits under the cap.
- Keeping the Mode's id on the Message, and retiring instead of deleting, keeps every stored Message readable.
- The prompt is the user's own instruction to their own assistant, from the same trusted origin that sets the Harness
  Settings. It never comes from model output or Connector content.

## Considered options

- **Keep the Mode line in the Message.** Rejected: two Stances in one prompt, and the Braindump exception.
- **Delete a Mode for good.** Rejected by the user: Messages name their Mode.
- **Only the built-in prompts editable.** Rejected by the user: they want their own Modes.
- **Version the prompts per Message.** Not done. A changed prompt applies from the next reply; earlier replies keep
  their text, not the prompt they were written under.

## Consequences

- The `Mode` enum leaves the session contract; `UserMessage.mode` is a string id.
- A changed name, place or Stance may push a saved prompt over the cap after it was saved. The reply then holds the
  short Sparring Stance rather than failing.
- Each built-in now has one slash command (`/spar`, `/dump`, `/answer`, `/plan`, `/decide`, `/reflect`); the aliases
  `/sparring`, `/braindump` and `/ask` are gone. The user can change a command on the settings page.
- The sparring eval has a case with a turn in each of Answer, Plan, Decide and Reflect (category Modes). A Mode the
  user writes is not evaluated.
- Open this again when the model may choose a Mode itself (ADR 0042), or when a prompt must be longer than the cap
  allows.
