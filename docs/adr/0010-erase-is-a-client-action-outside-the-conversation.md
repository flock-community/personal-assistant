# Erase is a client action outside the conversation

## Context

- Erase destroys a Fact and everything derived from it (ADR 0001). It cannot be undone.
- The model reads Utterances. A request to forget something, said in a session, would reach the model as input.
- A model can misread an Utterance, or act on text the user quoted rather than meant.

## Decision

The user erases from the client, with a control that is not part of the Session. The user selects a Fact on a Notebook page and confirms the erase. The backend exposes one erase endpoint. The assistant never erases in response to an Utterance.

## Why

- An irreversible act must not depend on how the model interprets an Utterance.
- A separate control with a confirmation step asks the user outright, which is active Calibration.
- The user erases where they read what is held: the Notebook.

## Considered options

- **Erase from the conversation.** Rejected. The model would decide when to destroy data.
- **Erase from a CLI on the backend host.** Rejected. The user does not work on the backend host, and the Notebook is in the client.

## Consequences

- The client must show Facts in a form the user can select.
- The erase endpoint is foundation. The first client that calls it is throwaway.
- Suppress and Supersede in conversation stay open questions. This decision covers Erase only.
