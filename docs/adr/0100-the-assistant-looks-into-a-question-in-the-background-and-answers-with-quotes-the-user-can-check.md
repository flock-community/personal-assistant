# The assistant looks into a question in the background and answers with quotes the user can check

Status: built, with the Feature off. The measurement under "When it is good enough to switch on" has not run yet.

The evidence is in `docs/research/background-chores-2026-12.md`.

## Context

- Some questions need many notes and mails to answer. Example: "What did we agree with the contractor about the
  kitchen, and what is still open?" The answer can be spread over six mails and three notes.
- A chat reply cannot do this well. It makes at most 4 calls to tools, besides changes to Tasks and Events. The text
  of two long mails can fill the space the model has for one reply.
- A chat reply that is cut off by a restart is lost, with everything it had read. The user must ask again.
- The other background work does not cover this. A Mail Inbox Run handles new inbox mail (ADR 0074). A Scheduled Task
  makes one call to the model over a fixed set of sources (ADR 0080). Neither searches for the answer to a question.
- The laptop sleeps, restarts and has one model, which the user also needs for chat.
- Local models of our size are good at one small step and poor at long tasks they must steer themselves. In one
  published test, a 26B model passed 96% of the tasks that need one tool call, and none of the longest tasks.
- Models state things their sources do not say. An answer the user cannot check has little use.

## Decision

We add the **Chore**: work of many small steps that the user starts and the assistant does in the background. Each
finished step is saved, so a restart does not lose it.

The first kind of Chore is **Look into this**. The user asks a question. The assistant searches the user's notes and
mail, reads what it finds, and posts one answer in the Session. The answer is a short summary and a list of points. Every
point has a quote, and names the note or mail it came from. A mail is a link that opens it. A note is named by its path,
because the client has no page that shows a note.

This kind only reads. It sends no mail and changes no note, Task or Event.

### What the user sees

1. The user types a question and presses "Look into this". The user ticks where to look: the notes, and each connected
   mail account. Ticking a mail account is the Approval to search and read that account for this Chore only.
2. A card appears in the Session. It shows the question, the searches, and the progress: "Read 7 of 18. Now: Kitchen
   quote, 12 November". The user can close the client or go on chatting.
3. The answer arrives in the same Session. Example:

   > You agreed on oak worktops and delivery in week 6. The price of the sink is still open.
   >
   > - Oak worktops: "we go for the oak, as discussed" (mail from Peter, 12 November)
   > - Delivery in week 6: "installation starts Monday 8 February" (note Projects/Kitchen)
   > - Sink, open: "I will send you the price of the sink" (mail from Peter, 3 December)
   >
   > Searched the notes and Gmail with 5 searches. Found 18, read 17. Could not open 1: mail "Final offer", 9 January.

4. "Stop" is on the card the whole time. The user then gets the quotes found so far.

### How it works

The program decides which step comes next. The model gets one small task at a time and has no tools.

1. **Choose searches.** The model turns the question into at most 6 searches.
2. **Search.** The program runs them, removes duplicates and keeps at most 18 notes and mails. It holds 7 of the 25 back
   for the second round of searches.
3. **Read one at a time.** The model gets the question and the text of one note or mail. It returns the passages that
   help to answer the question, copied word for word. The program looks up each passage in the text. It throws away a
   passage that is not there. A text too long for the model is read up to a fixed length, and the answer says so.
4. **Look once more.** The model sees the passages and may ask for at most 3 more searches. This happens once. The
   limit of 25 stays.
5. **Answer.** The model writes the points from the saved passages only, and names the passage behind each point. The
   program removes a point that names no saved passage, and adds the quotes and links. The model then writes the summary
   from the points that are left.

The program writes the last lines, about what was searched, read and missed. It counts them from the saved steps. The
model does not report on its own work.

### What happens when something goes wrong

- **The backend restarts.** The Chore goes on by itself from the last saved step. Only the step that was under way is
  done again. That is safe, because every step only reads. A mail that is read again writes a second Disclosure.
- **The user sends a chat message.** The chat goes first. The Chore drops the step under way and does it again after
  the reply.
- **A step fails.** The program tries it at most 3 times, also across restarts. It then skips it and the answer names
  what was skipped. A step dropped for a chat message does not count as a try.
- **The model server is down or has no memory.** The Chore waits, and the card says why.
- **Nothing is found.** The answer says so and lists the searches. It does not guess.
- **The Chore takes too long.** After 30 minutes of work it stops reading and answers from what it has. Time asleep or
  waiting does not count. The answer names what was not read.

A Chore ends in one of four ways, and the card says which: **finished**, **stopped by you**, **limit reached** or
**failed**. A Chore that could not search any of the places the user ticked ends as failed, never as finished.

One Chore works at a time. A second one waits its turn, and its card says so. A waiting or working Chore goes before
Scheduled Tasks and Mail Inbox Runs. It does not wait for quiet hours or for the user to be idle, because the user is
waiting for the answer.

### What is stored

- One row per Chore: the question, the places to look, the limits and how it ended.
- One row per step: what it is about to do, saved before it starts, and what came out, saved when it ends.
- A read step keeps the passages and the link. It does not keep the full note or mail.

Both are Personal Data. Erase Everything stops a working Chore and deletes the rows. A Chore is deleted with its
Session. The Audit Export lists the Chores with their steps. Erase of a Disclosure also blanks the passages that came
from that call and removes the points and the summary written from them. The answer itself is a Message and keeps the
quotes, as every reply does.

The answer is stored as a Message of the assistant, with the passages attached as Connector content. No Extraction
runs over it, so nothing another person wrote becomes a Fact about the user. A later turn in the Session follows the
existing rules for a turn that holds Connector content (ADR 0020, ADR 0065).

### Rules for a later kind of Chore that changes something

"Look into this" does not need these rules. We fix them now, because they decide whether the user can trust a Chore.

- Each Outward Act asks for its own Approval and shows the exact content. The Chore waits for the answer.
- The program saves that it is about to act, and makes sure the record is on the disk, before it acts. When it cannot
  save, it does not act.
- After a crash it can be unknown whether the act happened. The Chore then checks at the Connector if it can. If it
  cannot, it tells the user "this may have been done" and asks. It never repeats the act by itself.

## Why

- **It answers questions the assistant cannot answer today.** The user finds what was agreed months ago without
  searching notes and mail by hand.
- **The user can check it.** The program compares each quote with the source, so a quote cannot be invented. In a study
  with 308 people, sources lowered trust in wrong answers. Explanations without sources raised trust in wrong and right
  answers alike.
- **Small steps suit a local model.** Reading one text and copying passages is the kind of task it does well. The
  program does the counting, the order and the stopping, which it does badly.
- **Each step fits.** The model reads one text at a time, so 25 mails need no more space than one.
- **Saved steps make a restart cheap.** In a published test with a 26B model on llama.cpp, work that went on from
  saved results ended the same as work that was never interrupted.
- **Text from strangers can do little harm.** A mail can contain instructions meant for the assistant. The model that
  reads it has no tools. The mail can still mislead the answer, and the quote shows the user where that came from.
- **The user starts it.** No text the model reads can start a Chore.

## Considered options

- **Raise the limit of 4 calls in a chat reply.** Rejected. The texts do not fit together in the space of one reply, a
  restart still loses everything, and the user has to wait.
- **Give the model tools and let it decide each step until it is done.** Rejected for now. Small models repeat
  themselves, stop too early or do not stop. There is evidence that larger local models choose steps well, so we
  compare this again when we have our own measurements.
- **Start with a list of mails that need an answer.** Rejected. The Mail Inbox Run already proposes this for new mail.
- **Start with merging sync conflicts in the notes.** Rejected. Each change needs the user's Approval, so the user is
  the slow part and background work saves little.
- **Search the web too.** Deferred. Each web search asks for an Approval (ADR 0054), and the search returns only short
  extracts of pages.
- **Search Facts and earlier Sessions too.** Deferred. No search over them is on offer as a step today.
- **Use an existing workflow product, such as Temporal.** Rejected. It adds a server or a library with its own rules
  for how code is written and changed. Two tables in the database we have are enough.
- **Keep the full text of each mail that was read.** Rejected. It stores a second copy of private mail, and the
  passages are enough to go on after a restart.

## Consequences

- The first search uses only the user's question. The second round of searches is chosen after the model read notes and
  mail, so words from a note can reach the mail provider in a search. The card shows every search, and each one writes
  a Disclosure. A user who does not want this leaves the mail accounts unticked.
- A quote proves that the words are in the source. It does not prove that the assistant drew the right conclusion, or
  that it found everything. The summary above the points has no quote of its own. The answer always says how much it
  searched and read.
- Ticking a mail account approves a set of searches the user has not seen yet. ADR 0020 has the user approve each exact
  request, or a tool for a Session or for always. We extend it for reads, as ADR 0080 did for the scope of a Scheduled
  Task.
- The search is by words. A note that uses other words for the same thing can be missed.
- Chat replies keep their own way of saving. This decision does not make a chat reply survive a restart.
- Chore is a Feature with a switch on the Features page (ADR 0084). It amends ADR 0041: Erase Everything also waits for
  the step under way.
- The client asks for the state of a Chore while one is waiting or working, so the answer appears without a reload.
- `CONTEXT.md` has the term Chore.

### When it is good enough to switch on

The limits (6 and 3 searches, 25 texts, 3 tries, 30 minutes) are starting values. We measure before we switch the
Feature on by default, on made-up notes and mail:

- 20 questions, of which 5 have no answer in the sources. Each question runs 8 times, because one good run proves
  little.
- At least 16 of the 20 questions are answered correctly in all 8 runs. For a question without an answer, "not found"
  is the correct answer.
- At least twice as many questions pass as with a chat reply under the same test.
- We stop the backend during each kind of step. No finished step is done again, and every Chore reaches an end.
- We record the time to an answer. Half of the Chores finish within 10 minutes on the user's laptop.

If it does not pass, the Feature stays off and we open this decision again. We also open it again for a kind of Chore
that acts, for web search, or when a model steers itself well enough in the same test.
