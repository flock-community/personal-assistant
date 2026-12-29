# Jira issues assigned to the user are Linked Tasks, and the assistant never deletes one

Amends ADR 0046 and ADR 0049.

## Context

- The user has work in Jira Cloud and wants it next to their own Tasks.
- A Jira site belongs to a team. It can hold hundreds of projects, and most issues in them are not the user's.
- An issue can go to another person. For the user it is then gone, and it still exists.
- Jira has no list of changes since a point and no key that makes a repeated write safe.
- Each project has its own workflow. An issue is completed by a transition, and a status in the category "done" can
  also mean that the work is refused.
- A description is a document with formatting. A Task has plain text.
- The search can lag behind a write by some minutes. A request for one issue does not.
- Jira can answer a request with a refused token as if nobody is signed in: an empty search, or a 404 for an issue.

## Decision

The Jira Extension keeps the open issues that are assigned to the user. The projects it offers are the projects of
those issues. It reads all of them on each Sync. An incomplete read is an error.

The address of the site and the email of the account are configuration. The Extension is listed only when both are set.
The token is in the storage of the Extension (ADR 0051). Every read first asks Jira which account is signed in, so a
refused token never looks like a deleted task.

For ten minutes after a write, the Extension leaves the issue out of what the search returned. The Sync then asks for
an open one by its id, so an old answer of the search does not undo what the user did here.

An Extension says whether its Connector is shared with a team. When it is:

- An issue that is gone is never created again. A Task that the user changed here stays, without its link.
- A sub-task whose parent went to another person becomes a Task of its own.
- The Features page and the question before a delete say that the delete is not carried out at the Connector.

Each write reads the issue first and sends only what differs.

- **Complete.** The Extension takes the transition to a status named Done, Closed or Resolved. It refuses any
  other, also when it is the only one, because it can be "Won't do".
- **Change.** The Extension writes a description only when the one in Jira is plain text. Otherwise it refuses, and
  after three attempts the Task has Jira's text again and shows which text was replaced.
- **Create.** The new issue is assigned to the user. The Extension stores the write key before it sends the request
  and the id of the issue after it. A create with no known answer is not sent again.
- **Delete.** The Extension refuses and sends nothing. After three attempts the Task is back with a note.

## Why

- A second or a deleted issue is visible to the whole team. A change that is not sent is visible to the user only.
- A request for all projects would list hundreds that the user does not work in.
- Plain text over a formatted description would destroy the work of another person.

## Considered options

- **Keep every issue of a chosen project.** Rejected. The Tasks are the user's own work.
- **Search for the issue of a create with no known answer.** Rejected for now. A search by title can find another
  issue.
- **Refuse the delete when the user asks for it.** Rejected for now. The note about a failed delete exists already.

## Consequences

- An issue in a workflow that ends in another name, such as "Shipped" or "Gereed", cannot be completed from here.
- A create with no known answer leaves a Task here that was not sent. If Jira made the issue, the next Sync brings it
  in as a second Task here.
- The title of a Linked Task starts with the key of the issue, such as "ABC-123 Fix the login". The key is not written
  to Jira.
- A read takes at most 5000 open issues. More is an error.
- The view of a Sync says whether the Connector is shared, so the client says before a delete that the Task comes back.
- Each refused delete writes a Disclosure, although nothing is sent to Jira.
- The tests use a fake Jira. The Extension has not run against a real site yet.

## Amendment: the user sets up Jira on the Features page (2026-12-26)

The address and the email in `.env` needed a file edit and a restart, and until then nothing in the app named Jira. The
other Connectors are set up on the Features page (ADR 0088).

Jira is always listed, except in the demo. One form takes the address of the site, the email and the token. All three are
in the storage of the Extension (ADR 0051), and only the token is never shown again. A save takes effect at once.
`PA_JIRA_URL`, `PA_JIRA_EMAIL` and `[connectors.jira]` are ignored, and the backend logs a warning when one is there.

- The address is kept as its origin and must be https. The Extension reaches that origin only.
- Another address or email needs its token in the same save. The backend has no authentication, so without this rule a
  local program could send the stored token to an address of its own.
- The account can change only while Jira is off and no Linked Tasks of it are here: the id of an issue names another issue
  at another site. The user removes the data first. The chosen projects are then cleared too.
- The change waits for a Sync under way.
- Forget setup removes the address and the email too, unless Linked Tasks still belong to them.

An Extension names the values it needs beside its token, so the core knows no Jira.

We rejected keeping the environment variables next to the form: two places for one value, and a restart for one of them.

## Amendment: open issues assigned to nobody are Linked Tasks too (2026-12-29)

A backlog is mostly issues that nobody has taken yet. The user wants to see and
plan it here too.

The Extension also keeps the open issues without an assignee, in the projects the user keeps. The rules above apply to
them, with these differences:

- An issue that someone else takes is gone for the user, and its Task is removed at the next Sync.
- The projects offered are also the projects of these issues.
- A change or a completion here does not assign the issue to the user. A new issue is still assigned to them.
- They are read with a search of their own, the newest 1000. A site can have more than that, and it must not stop the Sync
  of the user's own issues. An issue left out is not taken for deleted: the Sync asks for a missing one by its id.

A setting to leave them out was not added. The choice of projects already limits what is kept.
