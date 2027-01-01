# The Round becomes the scheduler and the user writes Scheduled Tasks

Amends ADR 0040, ADR 0049 and ADR 0062.
Amended by ADR 0104: a task may merge safe sync conflicts and ask for other changes, when the user lets it.

## Context

- A Round runs in the background while the user is idle and writes the Latest developments (ADR 0040). Its gate is
  the switch, the quiet hours, no turn running, the idle minutes, the memory check of ADR 0052 and the interval. It
  gives way to a turn: it cancels the model call in flight and stores nothing. It stops after a time limit.
- The user wants the assistant to do things on a time or on an event: "remind me on Thursday to call the garage",
  "every Monday at 8, brief me on the week", "when a mail from the school arrives, tell me".
- A second scheduler next to the Round would repeat its gate and its way of giving way to a turn.
- The laptop sleeps and the backend can be down (ADR 0010, ADR 0011). A run can be missed.
- A Lookup that leaves the Custody Boundary carries its search words and parameters out. Nobody answers an Approval in
  the background (ADR 0040).
- Small local models call tools unreliably. One call with a reply schema works (ADR 0005, ADR 0040).
- A Session that holds Connector content is tainted (ADR 0048). A mail attached with Discuss in chat is stored as one
  exchange on the opening Message of a new Session (ADR 0058).
- No path exists from the laptop to the phone for a notification. The Android app records voice notes and sends them
  to the laptop (ADR 0056); it receives nothing.
- The client has no diagram renderer.

## Decision

The Round's service is the scheduler. It runs **Scheduled Tasks**. The Round is its first, built-in task, "Latest
developments", and it runs as before. A second built-in task, "One thing off the list", and the tasks the user writes
run under the same gate, with these differences.

**A task.** A task has an optional name of at most 60 characters, a prompt in the user's words, a trigger, a scope, a
"wait until you are idle" setting and a switch. The trigger is a time, once or every hour, day or week from a first time on the user's clock, a new mail that
matches a Gmail query, or new Latest developments. "Wait until you are idle" is on by default for every task. The user
creates a task, changes its name, prompt, trigger, time or query, scope and "wait until you are idle", switches it and
deletes it on the Features page, in the Feature that was Rounds. A changed trigger, time or query is taken as creating
the task takes it: the task is due at its new time, a one-off at a time that has passed is refused, and a mail trigger
with another query, or a task that becomes or stops being one, looks at the mail afresh. Creating a repeating task or
switching one on never runs it at once: it is due at its next time, a first time that has passed moves on by its
trigger to the next one after now, and a task without a time is due a full hour, day or week from now. A mail trigger
looks at once, since its first look only remembers the mail it found. "Run now" is the way to run a task at once. The built-in tasks keep their
prompt and their switch as the only things the user changes.
The Feature's switch starts and stops every scheduled run.

**The gate.** A task runs when its time came, outside the quiet hours, when no turn runs, when the model server has
memory, and, with "wait until you are idle" on, when the user was idle for the Round's idle minutes. A run that fell due while no wake ran
for more than 3 minutes, as while the laptop slept or the backend was down, counts as missed, and it waits until the user was idle for at least 5 minutes. A repeating task
then moves to its next time after now: the runs it missed are caught up once. Each task has "Run now". A run now
ignores the switch, the time, the idle wait and the quiet hours, and still gives way to a turn.

**Giving way.** A turn interrupts a run as it interrupts a Round: the call in flight is cancelled and nothing is
stored but the run's outcome. The task stays due and runs again at the next wake. After 10 interrupted runs in a row,
the run ends as failed and the task moves to its next time.

**Lookups.** A run reads what a Round reads, with every local source on: the changed Vault notes, their note tasks and
the next 24 hours of the Calendar. These reads stay inside the Custody Boundary and need no scope. A run reads a
Connector outside the boundary only when the task's scope holds it. The user sets the scope when creating the task,
and that scope is the task's standing Approval. The scope can hold Gmail: the run then reads the inbox, or the task's
own query for a mail trigger, every 15 minutes, with the headers and the snippet or stored summary, as a Round reads mail. A mail
trigger puts Gmail in its scope. A run offers the model no tool. The model makes one call with a reply schema, so no
Lookup goes beyond the scope and no run asks for or answers an Approval.

**Output.** A run posts its answer, at most about 150 words, as a Message from the assistant in a new Session named
after the task. When the run read mail, or Latest developments written from mail, that data is stored as one Gmail
exchange on the Message, as ADR 0058 stores a mail. The Session then holds Connector content and a turn in it is
tainted (ADR 0048). The output never enters the System Framing. No Extraction is recorded for the Message, so nothing
of a run enters Recall until the user talks about it in that Session. The session list shows a Session with a title
also when it holds no Message from the user.

**One thing off the list.** A built-in task with this prompt: "As a private, personal assistant, your goal is to help
and further the projects, tasks, plans and possibly intentions of your user, according to their priority. Check the
latest notes, projects, tasks, emails, chat sessions and facts. Identify where you can add value. Pick one thing off
the list, do the gruntwork, and when done, surface it to the user in a single sentence." It runs every day, waits
until the user is idle, has an empty scope and is switched off. The user can change its prompt and switch it on. It
cannot be deleted. When it is missing, as after Erase Everything, the scheduler stores it again with its defaults.

**Storage.** The tasks and their last 200 runs are Personal Data in the encrypted database (ADR 0030). A look of a
mail trigger that finds no new mail is not kept as a run. A mail trigger remembers every mail its last look found, so a
mail the user archived hides no newer one. A failed run keeps why it failed: the model call
failed, or a turn interrupted it 10 times in a row. That cause holds nothing the run read, and the Features page shows
it. Erase Everything deletes the tasks and their runs. The Audit Export lists each task under its name, or the start of
its prompt, with its prompt, trigger and scope, and its runs with the Session each posted in and why a failed one
failed.

**In the menu.** While the Feature is on, the menu lists Scheduled tasks beside the other views, at `#/scheduled` and
G R, with the same tasks, built-in tasks and quiet hours as the Feature's Settings. While it is off the menu has no
row for it, and its address says it is off and offers to turn it on.

## Why

- One gate and one way of giving way to a turn keep the model free for the user, for every task. The Round's own rules
  stay as they were, so the Latest developments do not change.
- A local read sends nothing out of the boundary. A read outside it sends only a query the user wrote or the fixed
  inbox query, under the scope the user set.
- One call with a reply schema has no tool to misuse. Text injected into a note, an event or a mail can at worst skew
  the Message, and a mail in the Session makes the next turn tainted.
- A Message in a Session is where the user already reads the assistant. The user can answer it there, and any Outward
  Act the user then asks for follows the Approvals of a turn.
- A missed run that waits for 5 idle minutes does not take the model from a user who just opened the laptop.
- A retry limit ends a task that a busy user interrupts all day.

## Considered options

- **A scheduler next to the Round.** Rejected. It repeats the gate and the yield.
- **A run as a turn with tools, and a Lookup outside the scope recorded as blocked.** Deferred. Small models call tools
  unreliably, and a run with tools needs a way to store a proposed Outward Act as a pending Approval outside a turn.
  Until then a run cannot make a Lookup the model asked for, so there is nothing to block.
- **A pending Approval as output.** Deferred with the tools. A pending Approval today resumes a turn (ADR 0020, ADR
  0070); a run has no turn.
- **A notification to the phone.** Deferred. No channel from the laptop to the phone exists. Web Push leaves the
  Custody Boundary through a push service; a socket from the Android app or a push server on the laptop needs its own
  decision.
- **A diagram in the Message.** Deferred. The client renders no diagram format.
- **Every run in one Session for each task.** Rejected for now. A new Session for each run needs no Extraction rules
  for a reply that answers no Message.
- **Catch up every missed run.** Rejected. A daily task that slept for a week would run seven times.

## Consequences

- Amends ADR 0040: the Round is the built-in task "Latest developments". Its switch on the Features page is the
  switch of every scheduled run. A task other than the Round may read Gmail when its scope holds it, and posts a
  Message in a Session. The Round's interrupted runs are tried again at the next wake without a limit, as before.
- Amends ADR 0049: a Sync may act under the Approval given at connect. A Scheduled Task never acts. Its scope is a
  standing Approval for reads only.
- Amends ADR 0062: the output of a run is a Message from the assistant. No Extraction is recorded for it, so it adds
  no Facts and no stems to keyword Recall.
- A run does not read the Tasks of the task list, the Sessions or the Facts. The prompt of "One thing off the list"
  names them, and the model sees only what the run reads.
- Web search is not in a task's scope. ADR 0054 asks an Approval for every query.
- The mail-assist sweeper blanks the mail exchange of a run's Session that the user never wrote in, as for a mail
  Session (ADR 0058).
- A task the user gave no name goes by the start of its prompt, in its Sessions and on the Features page.
- The Features page does not say "Round": the user sees the built-in task as "Latest developments" and the Feature as
  "Scheduled tasks". The code and these ADRs keep the word.
- Latest developments has its own switch, `rounds.developments`, on by default, apart from the Feature's switch, which
  still starts and stops every scheduled run. With it off and "One thing off the list" off, no task is active while the
  Feature stays on for the user's own tasks. "Run now" still runs it. While a task on new Latest developments is switched on, Rounds run
  regardless, since only a Round gives it new Latest developments. That task reads the brief itself; with the switch off,
  no chat reads it, so a brief written from mail stays out of every turn.
- Open this decision again when a run should use tools, propose an Outward Act, or reach the phone.
