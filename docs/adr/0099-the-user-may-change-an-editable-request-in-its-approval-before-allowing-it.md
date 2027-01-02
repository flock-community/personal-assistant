# The user may change an editable request in its Approval before allowing it

Amends ADR 0020 and ADR 0098.

## Context

- ADR 0020 binds an Approval to the exact arguments the model wrote: the user allows that call or refuses it, and a
  refusal can carry a reason to the model. To get a different call, the user refuses or writes a new Message, and the
  model tries again.
- ADR 0098 lets the assistant prepare a set in Ableton Live with `ableton_prepare`. Its Approval shows the plan: the
  tempo, and per track a name, an instrument and up to 4 audio effects. Users want to take out an effect, swap an
  instrument or add a track before allowing the plan. A round trip through the model for each such change is slow on a
  local model, and the model can get it wrong.
- Users also want to brainstorm about the plan before they allow it, such as which instrument suits a pad. A new
  Message leaves a pending request open, and the turn tells the model about the call that waits (ADR 0085).
- A request stores its canonical arguments and their hash. The call that is sent, its Disclosure and the exchange the
  model reads all take the arguments from the stored request. Erasing a Disclosure finds the exchange by the same
  arguments text.
- `Connector::preview` already checks a call before the user is asked, and gives the text the Approval shows.

## Decision

- A Connector tool declares `editable` in code, as it declares its choices. Only `ableton_prepare` does.
- A request of an editable tool says so (`editable` on the wire). `GET /approvals/{id}/editor` returns what the client's
  editor offers, as JSON with a `kind`, from `Connector::editor`. For `ableton_prepare` that is `ableton-set`: the
  names of the instruments, drum kits and audio effects of Live's library, and the limits of a plan. While Live does not
  answer, the lists are empty.
- `POST /approvals/{id}/answer` takes optional `arguments`: what the user changed the request to. With Deny they are
  ignored. For a request that is not editable, that is not a JSON object, or that `preview` refuses, the answer is
  400 `approval-arguments-refused` with the reason, nothing is recorded, and the request still waits. Arguments equal to
  the stored ones are no change.
- A change is stored in the request before the answer, in one transaction: the canonical arguments, their hash, the new
  diff, and `edited`. From there the call goes as any allowed call does: the Disclosure, the exchange and what the model
  reads hold what the user allowed. The model's result starts with a fixed sentence that says the user changed the
  request, so it describes what was sent and not what it proposed.
- The client shows an editable request it has an editor for as that editor; `ableton-set` is a list of tracks with the
  tempo, each track's name, an instrument to choose, and its effects as chips to remove, add or move. Tracks
  move up and down, and an effect may be on a track twice. A new track is offered only while the library lists an
  instrument for it. A name the library does not list is marked. The card checks the limits before it offers Allow; the backend checks again. "Exactly what is
  sent" holds the plan as the user left it, in full, folded away under the editor.
- "Talk it over" in the card puts the user in the composer. The Message they send leaves the request open as any Message
  does (ADR 0085); the model reads the call that waits and answers. The user then changes the plan in the card, or denies
  it for a new one.

## Why

- The user is the one who decides what leaves; letting them narrow or change the call is within what the Approval is
  for. What is sent is still exactly what the user saw and allowed.
- `preview` is the check the model's call already passes, so a call the user wrote meets the same rules, in one place.
- Writing the change into the stored request keeps one source of truth: the hash check, the Disclosure, the transcript
  and Erase all keep working without a second copy of the arguments.
- Telling the model keeps its reply true to what happened.
- Brainstorming needs no new mechanism: a request that waits already reaches the model with its call.

## Considered options

- **Refuse with a reason, and let the model try again.** Kept for anything that is not a small change, and the only way
  for tools that are not editable. Rejected as the way to remove one effect: a model turn per change.
- **Edit any request's JSON in a text field.** Rejected: free JSON is easy to break, hides the limits, and would make
  every tool's arguments the user's to write, including those that send mail.
- **Keep the model's arguments and store the user's beside them.** Rejected: two copies to keep in step through the
  Disclosure, the transcript and Erase.
- **An editor endpoint per Connector.** Rejected for one generic route with a `kind` the client knows.

## Consequences

- The `approvals` table has `editable` and `edited` (V32). A Disclosure of an edited request records the user's
  arguments; the request no longer holds what the model wrote.
- A Connector that makes a tool editable must check the arguments in `preview`, since the user, not only the model,
  writes them.
- The client needs an editor per `kind`; a request whose editor it does not know, or whose arguments it cannot show in
  full, stays read-only.
- The editor reads Live's library when the card opens, which takes a moment while Live is busy.
- **Every Disclosure folds its arguments.** The Disclosure list shows one line of the arguments and keeps them in full
  under "Exactly what was sent", for every Connector, because a Set plan is long. A Set plan reads as its tempo and
  tracks above that. The arguments are still there in full, one click away (amends how ADR 0020 shows them).
