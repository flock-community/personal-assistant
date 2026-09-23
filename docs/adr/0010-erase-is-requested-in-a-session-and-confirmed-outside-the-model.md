# The user may ask for an erase in a Session, and confirms it outside the model

## Context

- Erase destroys a Fact and everything made from it (ADR 0001). It cannot be undone.
- Users refer to what they want gone in their own words, for example "remove what I said about Mary". A list of Facts with a button does not support that.
- The model reads Utterances. It can misread an Utterance, or act on text the user quoted rather than meant.

## Decision

The user can ask for an erase in a Session. The model then finds the Facts that match the request and proposes them. The model does not erase. The client shows the exact Facts and asks the user to confirm. The client confirmation is a control that the model cannot trigger. Only after the user confirms does the backend erase the Facts. The user can also select Facts on a Notebook page and erase them with the same confirmation.

## Why

- The user can say what to erase in their own words.
- The model finds the Facts, but the user decides. An irreversible act does not depend on how the model reads an Utterance.
- The confirmation asks the user outright, which is active Calibration.

## Considered options

- **The model erases directly from the Session.** Rejected. The model would decide when to destroy data.
- **A button on the Notebook only.** Rejected. The user must find each Fact without help, and cannot say what they want gone.
- **A CLI on the backend host.** Rejected. The user does not work on the backend host.

## Consequences

- The client needs a confirmation view that lists the proposed Facts.
- The backend needs a find step that returns Facts without erasing them, and one erase endpoint.
- A find step that misses a Fact leaves that Fact in the store. The confirmation view shows only what the find step returned.
- Suppress and Supersede in a Session are not covered by this decision.
- Erase is not in the v0 tracer bullet. This decision applies when Erase is built.
