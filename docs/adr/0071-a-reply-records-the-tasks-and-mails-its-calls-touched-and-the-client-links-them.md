# A reply records the Tasks and mails its calls touched, and the client links them

Amends ADR 0021 and ADR 0044 (the user attaches a mail to a new Session).

## Context

- In a turn, the model lists, creates and changes Tasks with the task tools, and reads mail with the Gmail Lookups
  `search_messages` and `get_message`. Each call is stored with the reply as an exchange (ADR 0021).
- The task tools name a Task by its title. The model never sees a Task's id, and the result it is told holds no id.
- A stored Lookup result is wrapped in the `<connector-data>` markers, escaped and cut to a token limit. The ids in it
  cannot be read back with certainty.
- The client does not receive the exchanges of a reply.
- The user wants to go from a chat to the Task or the mail a reply is about with one click.
- The web client had no addresses: the open tab and the open mail were component state.

## Decision

An exchange records the Tasks and mails its call touched or listed, as links: a kind (Task or mail), the id, and the
Task's title or the mail's subject at the time of the call. The backend fills them when the call runs:

- `list_tasks`: every Task the listing shows, in the order of the listing; none for the listing of archived Projects,
  whose Tasks the Tasks tab does not open. `create_task`, `edit_task` and `mark_task_done`: the Task, when the call
  changed it; the Task of the Subtask, when the call created or changed a Subtask.
- `search_messages`: every hit. `get_message`: the mail read.
- Every other call, a call that failed or was refused, and the exchange of a Discuss Session's opening Message: none.

The links are stored in `connector_exchanges.links` and with the exchanges of a pending Approval. Whatever blanks the
result of an exchange (Erase of a Disclosure, Remove mail, the mail-assist sweeper) removes its links.

A Session lists, for each reply, the links of its exchanges, each Task or mail once. The web client shows them as a
list of links under the reply: the first 5, and a "Show all N" button when there are more. A Discuss Session shows a link to its mail next to Remove.

The web client has two addresses in the hash: `#/mail/<id>` opens the Mail tab with that mail in the reading pane, and
`#/tasks/<id>` opens the Tasks tab on All tasks with that Task marked. No other view has an address. A mail the user
opens in the Mail tab sets the address to `#/mail/<id>`, without a step in the browser's history; closing the mail or
changing the folder or the search clears it.

## Why

- The backend knows the id at the moment of the call. Matching titles in the reply text links text that is not a
  Task, and misses a Task the model words differently.
- A link stored with its title needs no read of the Tasks or of Gmail when a Session is shown, and stays correct after
  a rename.
- A mail's subject is Connector content. Removing the links with the result keeps Erase complete.
- An address in the hash works on reload and needs no router and no server route.

## Considered options

- **Match Task titles in the reply text in the client.** Rejected. See Why.
- **Link only the listed Tasks and mails the reply text names.** Rejected by the user: every listed one is linked.
- **Link a Subtask itself.** Rejected for now. The Tasks tab has no address for a Subtask; the link opens its Task.
- **Read the ids back from the stored result.** Rejected. The result is escaped and may be cut.
- **Leave a deleted Task out of the links.** Rejected. The reply still names it; the Tasks tab says it is gone.
- **Give every view an address.** Rejected for now. Only a mail and a Task are linked to.

## Consequences

- A reply from before this decision has no links.
- A reply after `list_tasks` or `search_messages` shows one link per Task or hit, whether or not the reply names it.
- A link to a Task that was deleted opens the Tasks tab with "That task no longer exists." A link to a mail that
  cannot be read opens the Mail tab with "That mail could not be read."
- A Lookup or a task write that ran before a restart and is resumed from its stored result has no links.
- The TUI ignores the links.
