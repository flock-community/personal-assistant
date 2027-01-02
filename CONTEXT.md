# Personal Assistant

A private, at-hand personal assistant: voice and text capture, a sparring conversation, and two surfaces over one store of Facts — the Recall the assistant draws on, and the Notebook the user reads.

## Language

### Sparring and sessions

**Mode**:
How the assistant answers a Message from the user: the Stance the System Framing holds while a Session is in it. The assistant comes with Sparring, Braindump, Answer, Plan, Decide and Reflect; on the settings page the user changes any Mode's name, symbol, command and prompt, adds Modes of their own, and retires the ones they do not use, any of them as long as one stays in the menu. Only Sparring and Braindump are in the menu at first: the other built-in Modes start retired until the user ticks them on. A Mode is never deleted, because Messages name it. Every Message from the user carries the Mode it was sent in. A Session's Mode is the Mode of its last Message from the user, unless that Mode is retired; a new Session starts in the Mode the user chose for it, Sparring at first, and the Session of a Voice note in the Mode chosen for Voice notes, Braindump at first. The user switches it in the client, and the switch holds for the Session until the user switches again. The Mode changes only the reply: every Message enters Recall through Extraction the same way.
_Avoid_: Style, persona, tone

**Sparring**:
The assistant's primary Mode: questioning, pushing back, and holding a thread while the user thinks something through. Its value is the user reaching a better conclusion, not the assistant supplying one.
_Avoid_: Chat, brainstorming, consultation

**Braindump**:
The Mode in which the assistant records the user's loose thoughts instead of Sparring about them: it lists back what it understood, structured, and adds nothing. The user switches it on in the client, and the Sparring Stance tells the assistant to list loose thoughts back the same way when the user sends them in Sparring.
_Avoid_: Brain dump, note mode, dictation

**Answer**:
The Mode in which the assistant answers the question directly and briefly, without pushing back or asking a question back unless the question cannot be answered without one.
_Avoid_: Q&A, search mode, Lookup (a Lookup is a Connector call, not a Mode)

**Plan**:
The Mode in which the assistant turns a goal the user names into ordered, concrete steps with a first next action. It asks only what the plan cannot be made without.
_Avoid_: Roadmap, to-do mode

**Decide**:
The Mode in which the assistant sets out the options the user is weighing and what each costs, then asks the user to commit to one. It does not choose for the user.
_Avoid_: Recommendation, advice

**Reflect**:
The Mode in which the assistant mostly listens: it mirrors back what it heard and asks gentle, open questions, without challenging or solving.
_Avoid_: Therapy, venting mode, journaling

**Session**:
One conversation with the assistant, which the user opens and closes and may leave and return to. Several can be open at once. Only the user closes one; after a period without a Message from the user, the assistant processes it as if closed, and again after any later activity. Its boundaries are what make a conclusion a conclusion rather than a passing remark.
_Avoid_: Conversation, chat, thread

**Settled**:
An open Session the user has stepped away from: one quiet for a day, or one the user settles, listed below the active ones. Settling only moves it in the list; the Session stays open, and any later activity makes it active again. Unlike a close, it ends nothing: the assistant does not process a Session as closed because it is settled.
_Avoid_: Archived, done, snoozed

**Session title**:
The name the first Extraction gives a Session, for what the user came to do, so the user can find it again among the open ones. Written once and never renamed: unlike the Intent, it does not follow the Session as it moves on.
_Avoid_: Subject, topic, label

**System Framing**:
The standing instructions present in every turn of every Session: who the assistant is, how it spars, how it reads recalled records, and when it discloses the evidence behind an Inference.
_Avoid_: System prompt, persona, instructions

**Onboarding**:
The user's first Session, in which the assistant says what it is, what it holds and what it cannot do, and invites the user to talk about themselves so Recall starts with a seed. It is an ordinary Session with added instructions, not an intake form: everything it learns enters as Facts extracted from the user's Messages.
_Avoid_: Setup, intake, registration, profile

**Check-in**:
The fixed first Message of the first Session the user opens on a day, asking what they most want to achieve that day. The user's answer is **today's focus**: the assistant suggests starting there, and later in the day reminds the user of it when a conversation drifts away. It is asked again in each new Session until the user answers. The answer enters Recall through Extraction like any other Message; nothing else stores it. A Round relates the Latest developments to it.
_Avoid_: Morning prompt, daily goal, standup

**Context Assembly**:
Choosing what the assistant knows at a given turn, and how it is worded. The same Fact included or omitted, attributed or stated plainly, changes what the assistant does with it.
_Avoid_: Prompt building, context window management, RAG

### Rounds and focus

**Scheduled Task**:
Work the assistant does on its own on a time or an event: once, every hour, day or week, on a new Gmail mail that matches a Gmail query, or on new Latest developments. It has an optional name (without one it goes by the start of its prompt), a prompt in the user's words, a trigger, a scope, a "wait until you are idle" setting (on by default) and a switch; the user can change each of them, and a new trigger or time is taken as creating the task would take it. A failed run keeps why it failed, as a cause that holds nothing the run read. The scheduler runs it under the same rules as a Round: not in the quiet hours, not while a turn runs, and a turn that starts interrupts it and nothing is kept. An interrupted run is tried again, up to 10 times; a missed run is caught up once, after the user was idle for 5 minutes. It reads what a Round reads, and a Connector outside the Custody Boundary only when its scope holds it: the scope is its standing Approval. It changes nothing unless the user lets it: then it merges a sync conflict in which no line is lost itself, or asks for a change, which waits for the user's Approval in its Session (ADR 0104). It never answers an Approval. It posts its answer as a Message in a new Session; mail it read is stored there as Connector content. Two are built in: the Round, "Latest developments", and "One thing off the list", which picks one thing to work on and is off until the user switches it on. Each has its own switch, so every task can be off. "Run now" runs any of them at once.
_Avoid_: Cron job, job, automation, reminder (a reminder is one kind)

**Round**:
The built-in Scheduled Task "Latest developments": a background pass the assistant makes while the user is idle, to keep itself up to date: it reads the Vault notes the user changed, the note tasks in them, the next day of the Calendar and, when the user switches it on, the newest Gmail mail, and writes the Latest developments. It runs outside any Session, no Extraction follows it and nothing it reads enters Recall. It never makes a Lookup the model asked for and never an Outward Act, and it leaves the user nothing to answer. It does not start while a turn runs and stops when one starts. The user never sees the word: the client calls it "Latest developments".
_Avoid_: Heartbeat, cron job, background agent

**Latest developments**:
A short brief a Round writes for the assistant itself: what is new and coming up, related to today's focus. Each new one replaces the last. A turn reads the current one next to today's focus, as the assistant's own summary of outside data, until the day ends. It is not a Fact, not part of Recall and not System Framing, and the user never has to read it. Older ones are kept, up to a cap, for the Audit Export.
_Avoid_: Digest, daily summary, news, Round brief

**Note task**:
An unchecked `- [ ]` line in a Vault note, which a Round reads and never changes. It is not a Task: the user wrote it in a note, not in the task list.
_Avoid_: Todo, Commitment, action item

**Watermark**:
For one source, the point up to which a Round has read it. The next Round marks what came after as new.
_Avoid_: Cursor, checkpoint, last sync

**Matter**:
One thing that is stuck on a decision of the user, on the list the chief of staff keeps while its Feature is on: a question, its context, two or three options, a recommendation with its reason, and the items it comes from. It is open, answered, dismissed (the user said it needs no decision) or settled (its Task is done, its event is over, or what asked took it back). A Matter with a "waiting for" needs someone else to act first. Each option has one act the program knows: record the answer, write a message, plan an Event, add a Task, complete the Task, or move its due day. A message is a text the user reads, changes and sends; the program sends nothing. The act happens only when the user answers. Another part of the assistant can put its own question on the list as a Decision source, and gets the answer. The user never sees the word: the client calls it a "decision".
_Avoid_: Suggestion, Proposal (that is for a mail), to-do, issue

**Sweep**:
The background pass that finds Matters. It reads the open Tasks and what a Round reads, under the rules of a Round, and asks the model once, only about what is new since the last Sweep. It changes nothing but the list. The user starts one with "Look now", which also shows the model again what it saw before, except what the user answered or dismissed. It also reads what the user decided before, so it asks the same again only when something new came up, and then says what the user chose.
_Avoid_: Scan, check, Round

### Recall and the Notebook

Two surfaces over one store of Facts. Neither of them is called "memory".

**Recall**:
What the assistant can bring into a turn: the user's Messages, Facts, and the Consolidation summaries derived from them. The assistant is its sole author — a Fact enters only through Extraction or Consolidation, never by the user filing one directly. The user's verbs over it are Supersede, Correct, Erase and Suppress.
_Avoid_: Memory, the memory store, long-term memory

**Notebook**:
What the user opens and reads: a wiki the model writes from Facts and keeps in a folder (by default `~/vaults/assistant`) the user can open in any editor or Obsidian. Its pages follow the model of the user — one about the user, one per Thread, a Lexicon page per Thread and one per Relation — with an index and a log that no model writes. It is not Recall: Context Assembly never reads a page, and a Fact enters Recall only through Extraction, a Page edit included. A page is written again whenever its Page sources change.
_Avoid_: Knowledge base, second brain, notes, export

**Page sources**:
The Facts one Notebook page is written from, recorded with the page, so Erase and Correct know exactly which pages to write again. Only `asserted` and `confirmed` Facts are sources.
_Avoid_: Citations, references, backlinks

**Page edit**:
A change the user made to a Notebook page in the Notebook folder. The assistant reads it back as a Message from the user, framed as page text, so what it states enters Recall through Extraction; the next version of the page keeps it.
_Avoid_: Sync, import, write-back

**Vault**:
The user's own folder of notes, such as an Obsidian vault, which the assistant reads for context and, on the user's Approval for each one, adds new notes to, changes, and moves to the vault's own trash, anywhere but its hidden folders and the Notebook folder. The user sees each change before it happens, and a note that changed since the assistant read it is not changed. The notes stay on this machine, so a read needs no Approval and leaves no Disclosure; the notes the user changed last lead every turn. The model reaches it through tools offered like a Connector's, though no outside service is involved. It is not the Notebook: the user writes the Vault, the model writes the Notebook, and the Notebook folder is never read as part of the Vault. It is not Recall: a note becomes no Fact. The user chooses it on the settings page, next to the Harness Settings but not one of them: it is a path, checked against the file system when saved.
_Avoid_: Second brain, knowledge base, notes folder, personal vault

**Sync conflict**:
A Vault note with the copies Syncthing put next to it when two devices changed it before they synced, named `<note>.sync-conflict-<date>-<time>-<device>.<ext>`. The model finds every one with the `vault_conflicts` Lookup, so the user need not name the files, and merges the copies into the note with an edit that moves the first copy to the vault's trash, then moves each further copy there too, each on the user's Approval; it deletes none of them (ADR 0064).
_Avoid_: Duplicate, conflict copy

**Statement**:
A Fact's canonical sentence: the user's Message said clearly, not a claim about the user. Grammar and disfluencies are fixed and deixis is resolved so the sentence stands alone; nothing may be added, characterised, or merged from a second Message. It is written when the Fact is extracted, rewritten only by Correct, and is what both the user and the model are shown. It follows the language of its source Message and never translates a Term. It says one thing, in the first person for what the user says about themself ("I bike to work"), and names anyone else ("Anouk lives in Lisbon").
_Avoid_: Summary, paraphrase, rendering, description

### The model of the user

Seven parts, split by lifetime. Durable: Backstory, Preferences, Relations, Lexicon. Ephemeral: Threads, Priorities, Commitments.

**Fact**:
One thing the assistant holds, carrying its Statement, its Subject, its Provenance and the interval over which it is true.

**Backstory**:
The durable Facts about the user's life that matter in any Session, whatever the Thread: work, where and with whom they live, family, health, history. What a friend of years would know without asking. A Fact whose Subject is a Relation is not Backstory; the user's relation to that person is. It is present in every turn, where an ordinary Fact enters only when Recall finds it.
_Avoid_: Profile, biography, user summary, core memory

**Preference**:
A durable Fact about how the user wants the assistant to work with them: the language they usually speak, what to call them and the assistant, how hard to push back, how long replies are. Backstory is what is true about the user; a Preference is how they want to be treated. When a Fact reads as both, such as the language they usually speak or their name, it is filed as a Preference, never Backstory.
_Avoid_: Setting, option, persona

**Subject**:
Who a Fact is about. The user, by default — or a Relation, when the Fact is about someone else in their life.
_Avoid_: Third party, entity, person

**Relation**:
A person in the user's life, held as one of the durable parts and addressable in their own right, so that facts about them can be gathered, suppressed or erased together. Two Relations are the same person only when the user says so; the assistant never proposes it. A Relation can hold mail addresses the user gave it; a mail is matched to a person by such an address, never by the sender's display name. An address is not a Fact: it never enters Recall, a prompt or the Notebook.
_Avoid_: Contact, third party, acquaintance

**Provenance**:
Who said so: `asserted` by the user, `inferred` by the assistant, or `confirmed` by the user agreeing with an inference. A confidence score is not a substitute — confidence answers "how sure", provenance answers "who said so".
_Avoid_: Source, confidence, certainty

**Inference**:
Something the assistant worked out rather than was told. It may shape what the assistant says; it may not be asserted about the user, and it may not leave the conversation. An Inference is only ever about the user: a Subject who is never present could never correct one, so none is formed about a Relation.
_Avoid_: Assumption, guess, deduction

**Attuned**:
Letting an Inference shape a reply while exposing the evidence it rests on, so the user can argue with the reasoning.
_Avoid_: Personalised, smart, contextual

**Presumptuous**:
Stating an Inference as a fact about the user, or acting outward on one. The failure Attuned is defined against.
_Avoid_: Overstepping, intrusive

**Thread**:
An ephemeral strand of the user's life that the assistant tracks, and the scope in which vocabulary binds — a term resolves differently inside a Thread than outside it.
_Avoid_: Topic, project, conversation

**Thread summary**:
The text Consolidation writes about one Thread from its current Facts, which Recall brings into a turn beside the Facts that match the Message. It is never edited: when a Fact it was made from is erased, it is written again from the Facts that remain.
_Avoid_: Thread description, overview

**Lexicon**:
The durable vocabulary bound to a Thread: the terminology of a workplace or a practice, accreting over months. The only part of the model that is durable and Thread-scoped at once, which is why it is named rather than folded into Backstory.
_Avoid_: Glossary (this repo's `CONTEXT.md` is the glossary), dictionary, jargon list

**Term**:
One entry in a Lexicon. It is a Fact like any other, so a term whose meaning shifts is Superseded rather than overwritten, and its history is a record of how the user's world changed.
_Avoid_: Definition, keyword, tag

**Intent**:
What a session was _for_, as distinct from what was said in it. Computed when the session goes quiet and again when the user closes it; each computation replaces the last.

**Calibration**:
Exposing an inference so the user can correct it. _Passive_ annotates the reasoning inline and requests nothing; _active_ asks outright, and is reserved for irreversible acts. Silence is never confirmation — it leaves a Fact `inferred`.
_Avoid_: Confirmation, validation, checking in

**Read-back**:
The assistant showing the user the Statements it extracted, so the user can correct misheard or garbled wording. It shows Statements, not a summary, and carries no Inference; agreement changes nothing.
_Avoid_: Summary, recap, confirmation

**Extraction**:
The assistant's second turn after each reply, in which it writes Facts from the exchange it just had instead of while it answers the user. What the user said enters as `asserted`; what only the reply worked out enters as `inferred`. It runs after every reply, where Consolidation runs over completed Sessions.
_Avoid_: Consolidation, ingestion, memory write

**Consolidation**:
A background pass over completed sessions that forms inferences, as opposed to inferring inline during a conversation.
_Avoid_: Distillation, summarisation, background processing

### Privacy and custody

**Sovereign**:
The property that the user's data stays under their own custody: nothing leaves their control unless they let it, and they can see everything that did.
_Avoid_: Local-only, self-hosted, offline

**Personal Data**:
Every artefact the system holds about the user or about anyone in their life, derived artefacts included: captured audio, transcripts, facts, embeddings, assembled prompts, replies, and logs. There is no lower tier, and a Fact is not a lesser artefact for having a Subject other than the user.
_Avoid_: User content, PII, sensitive data

**Claim**:
A statement about the assistant's privacy that the system can be held to today. A property that does not yet hold is not a weaker claim; it is _not yet claimed_.

**Custody Boundary**:
The edge of what the assistant can claim: everything its own code touches, on the user's own devices. The operating system's dictation layer sits outside it.
_Avoid_: Trust boundary, perimeter

**Delegated Capability**:
Sending a bounded sub-task to a model outside the Custody Boundary, carrying only what that sub-task needs. What may cross is exactly what the user read and approved, each time. Its one form today is a Delegation.
_Avoid_: Cloud fallback, remote inference, hybrid mode

**Delegation**:
Work the user hands to an external agent on their own computer, such as Pi or Claude Code: a Brief, one agent and one folder. It starts only after the user approved the Brief, and it ends with the agent's answer and, when files changed, a git branch for the user to look at. Another part of the assistant can propose one as a draft, which sends nothing. The agent runs with the user's rights, and what it sends itself is outside what the assistant can see (ADR 0103).
_Avoid_: Background agent, job, sub-agent, Chore

**Brief**:
The text an agent gets in a Delegation: what to do, why, and how to tell that it is done. It is all the agent learns from the assistant. The Latest developments a Round writes are not a Brief.
_Avoid_: Prompt, instruction, task (a Task is the user's)

### Connectors

**Connector**:
An outside service the user has connected, which holds the user's data and can act on their behalf, such as a mail account. The assistant reads from it with a Lookup and changes it with an Outward Act. The assistant ships some. The user can add others by the web address of an MCP server: the user then says which of its tools only read, each of its calls asks for an Approval, and none is allowed always (ADR 0094). It is not a model: sending a sub-task to an outside model is a Delegated Capability.
_Avoid_: Integration, plugin, source, MCP server (only for the server behind a Connector the user added)

**Mail account**:
One mailbox of the user, connected as a Connector of its own: Gmail, or an account the user added under a short name, at another mail service or at Gmail. A mail belongs to one mail account, and every Approval, Disclosure and Blocked Call names it. The Mail tab shows one account at a time. Every mail account can be searched and read; labels, archive and Report spam exist only where the account has them. For an account the user added, the assistant makes no sender check, reads nothing in the background, and offers the model no Outward Act. A removed account's name is not used again (ADR 0096, ADR 0101).
_Avoid_: Mailbox (for the connected account), mail Extension, mail provider, inbox

**Extension**:
What joins one Connector to the assistant for one kind of data, such as Tasks, by delivering that Connector's items in the form the assistant keeps them and carrying changes back. The assistant ships some; the user can add another for a Connector the assistant does not know. It is not the Connector: the Connector is the outside service, the Extension is what speaks to it. It is not a tool the model calls.
_Avoid_: Plugin, provider, adapter, integration

**Extension storage**:
A key-value store in the database that belongs to one Extension, where it keeps what it needs between requests, such as the token for its Connector. An Extension reaches only its own keys. Every value is secret: no route, log line or export shows one. It is setup, so Erase Everything leaves it.
_Avoid_: Settings, config, vault

**Feature**:
An optional part of the assistant that the user installs, sets up and switches on, on the Features page. It can use a Connector, directly or through an Extension, or be a capability of the backend such as Voice notes. The build ships every Feature; none is fetched. It goes through Install, then Set up, then its switch, and skips a step it does not need. The switch is apart from the setup, so switching it off keeps both. One that crosses the Custody Boundary switches on only after the user confirmed what it reaches. One that requires another does nothing while that one is off, and keeps its switch. The core of the assistant is not a Feature: the Modes, Recall and the budgets of Context Assembly stay on the settings page (ADR 0069). Every new optional part is a Feature. A new one has at most two places in the client: a view of its own, with a row in the main menu, and a section on the Features page (ADR 0084).
_Avoid_: Plugin, add-on, integration, module, app

**Features page**:
Where the user installs, sets up and switches on the Features: a list of the Installed or the Available ones beside the detail of one, with its Overview, Settings and Privacy. The model has none of its controls.
_Avoid_: Marketplace, store, plugin manager

**Sync**:
Bringing the Linked Tasks or the Events of a Linked Calendar and their counterparts at a Connector into agreement, in the background and outside any Session: the assistant takes in what changed at the Connector with a fixed Lookup, and sends each change the user made to a Linked Task or Event as an Outward Act, under the Approval the user gave when they connected that Connector. A change the model made asks the user first. The model never starts one and never reads the Connector in a turn: it reads the local Tasks. It is not a Round: a Round only reads and never acts.
_Avoid_: Import, mirror, write-back, replication

**Calendar**:
A named list of Events that the assistant keeps in its own store, with a colour and a switch for whether the assistant reads it. It is a Local Calendar or a Linked Calendar. The user shows and hides each one in the Calendar tab; the model reads the ones whose switch is on with its calendar tools (ADR 0077).
_Avoid_: Agenda, schedule, feed

**Local Calendar**:
A Calendar that exists only on this machine. "Personal" exists from the start; the user adds, renames and removes others. The user and the model create, change and delete its Events.
_Avoid_: Internal calendar, own calendar

**Linked Calendar**:
A Calendar that is the local copy of one calendar at a Connector, which an Extension lists and a Sync keeps in agreement. One Extension can serve several. It can be read-only, as an ICS address is. Its Events can be text written by someone other than the user.
_Avoid_: Synced calendar, imported calendar, subscription, remote calendar

**Event**:
One entry in a Calendar: a title, a start and an end or a whole day, a place and notes. An Event of a Local Calendar does not repeat and may name the mail or Task it came from. An Event of a Linked Calendar can be one occurrence of a series at the Connector; a change acts on that occurrence only. Attendees are shown and never written.
_Avoid_: Appointment, meeting, item

**Lookup**:
Reading from a Connector. What the request carries, such as search words, leaves the Custody Boundary; what comes back is text written by someone other than the user.
_Avoid_: Fetch, sourcing, retrieval

**Outward Act**:
Anything the assistant causes to happen outside the Custody Boundary that changes something there: a label, a draft, a sent mail. A change to the user's own notes in the Vault counts as one too, though the Vault is inside the boundary. Acting outward on an Inference is Presumptuous; an Outward Act on the user's Approval is not.
_Avoid_: Action, side effect, write

**Approval**:
The user's answer to a request to let something leave the Custody Boundary, given in a control the model cannot trigger. It holds once, for a Session, or always, or it is a refusal; what is approved is the exact request shown. An "always" is given either to the model or to a button the user pressed, such as Archive in the Mail tab, and never covers the other; a button offers no "for a Session", and no "always" for a mail the check flagged, whose sender check failed, or that was not checked (ADR 0066). An Approval for a mail account covers that account only (ADR 0096). The changes to the Tasks the model asks for in one turn are asked as one group: one card the user can allow all at once, with each change still its own Approval that the user can deny by itself; the turn goes on once each is answered (ADR 0070). In auto mode, a Harness Setting off by default, the model creates Projects and Tasks without an Approval; every other change still asks (ADR 0086).
_Avoid_: Consent, permission, confirmation

**Disclosure**:
The record of one thing that left the Custody Boundary: what was sent, to which Connector, when, and under which Approval. It is Personal Data. Erasing a Fact does not reach it, because the Connector still holds what it received.
_Avoid_: Egress log, audit log, outbound record

**Blocked Call**:
The record of one attempt to reach outside the machine that nothing the user allowed covers, stopped before anything was sent: a tool the model asked for that is not on offer, or a request or redirect to an origin outside the Egress Allowlist. It is Personal Data, because a tool name and its arguments are model output from the conversation. Where a Disclosure records what left, a Blocked Call records what did not.
_Avoid_: Refusal (the user declining an Approval), denied request, firewall log

**Egress Allowlist**:
The origins the backend's HTTP clients may reach, taken from configuration: the model servers, the calendar addresses and the address of a Connector whose Extension the backend runs itself, such as the user's task manager. The client of an MCP server the user added has the origin of that server alone. Every HTTP client is built over it. A Connector's own program keeps its own list.
_Avoid_: Whitelist, firewall, network policy

### Memory operations

**Supersede**:
Replacing what is currently true about the user while retaining the history of what was true before. For when the user's world changed; a record that was wrong from the start is Corrected instead.
_Avoid_: Update, overwrite

**Correct**:
Rewriting a Statement that misrepresents the Message it came from, such as a misheard name, leaving its validity interval unchanged and keeping no copy of the wrong wording. Applies only when the user says the Statement is wrong about what they said; any other change is a Supersede. Applied to a Relation it rewrites a misheard name in place and keeps its Facts; it never gives a Relation the name of another, which would merge two people.
_Avoid_: Fix, edit, amend, rectify

**Erase**:
Destroying a memory and everything derived from it, so that the user is right to believe it is gone. Applied to a Relation it destroys what is held about that person, but never the user's own memories that merely mention them. Applied to a link it parts the two names again: a link that was wrong is Erased, not Superseded.
_Avoid_: Delete, remove, forget

**Erase Everything**:
Erase applied to all Personal Data at once: every Session and Message with its Attachments, every Fact, Thread, Thread summary and Relation, every Project and Task, what the assistant stored about the user's mail and the log of its background runs over the mail, the Latest developments, the Scheduled Tasks and their runs, the Matters, the Disclosures and Blocked Calls, and the pages the assistant owns in the Notebook folder, so the assistant starts again as for a new user. What the user set up stays: the Connectors, the tools they always allow, the Harness Settings, the Modes, the Vault, the assistant's name and the Extensions' storage. What a Connector holds is not reached, so the next Sync brings the Linked Tasks back. The user confirms it by typing a word, in a control the model cannot reach.
_Avoid_: Reset, factory reset, wipe, delete account

**Suppress**:
Marking a memory so it never enters a conversation again and never renders in the Notebook, while keeping it stored and present in the Audit Export. The user's protection against untimely recall that does not cost them the memory. Applied to a Relation it reaches further than Erase does — every mention, not only what that person is the Subject of — because it destroys nothing. The Notebook gives no sign that a suppressed memory exists — a counter would be the same reminder wearing metadata.
_Avoid_: Hide, mute, archive

### Capture and exposure

**Utterance**:
One unit of input from the user, as the client and the copy the user reads name it. Always text: speech is transcribed by the operating system before it reaches the assistant, which cannot tell dictated input from typed. The client sends an Utterance as a Message. The server holds Messages and has no Utterance.
_Avoid_: Voice note, recording

**Message**:
One turn in a Session, in either direction. A Message from the user carries one Utterance and any Attachments sent with it; a Message from the assistant carries its reply. It is the unit the client sends, the unit a Session lists, and the unit the server stores. A Fact is extracted from a Message from the user, and the Audit Export pairs every Statement with the Message it was written from.

**Attachment**:
A file the user sends with a Message: an image, a video, a document or any other file, kept with its bytes until Erase. The assistant decides its kind from the bytes, not from the name. The model sees an image or a video only while the user says the model in use takes that kind; it reads a document's text up to a cap, and of any other file only its name, type and size. An Attachment is something the user showed, not something they said: Extraction reads that it was sent and never what it holds.
_Avoid_: Upload (for the stored thing), media, file (for the stored thing)

**Document text**:
The text the assistant reads from a document Attachment: a PDF, a Word document, or a text file such as Markdown or code. The model reads it after the Message's own words, marked as the file's and cut to a cap with a note that says so. A scanned page has no Document text.
_Avoid_: OCR, file content, extract

**Audit Export**:
The complete, provenance-bearing record of everything the assistant could recall, readable by Subject, pairing every Statement with the verbatim Message it was written from. It also shows what the assistant works out on read and carries into a turn: the focus of each day and the whole session state. Its job is proof, so its shape is fixed and it is the one surface that hides nothing — inferred Facts and suppressed Facts appear here and nowhere else. It also lists what the assistant stored about the user's mail: summaries, verdicts and drafts, with who asked for each, the prefetch or the user (rows from before the run log show none), the log of the sweeper and prefetch runs, and the Latest developments that Rounds wrote. It lists each Scheduled Task with its prompt and scope, and its runs with the Session each posted in, and each Matter with its answer.
_Avoid_: Data dump, backup, memory export

**Topic Digest**:
A Notebook page scoped to one topic or project: a selective read shaped by the user's stated preferences. A product surface; it discharges no claim.
_Avoid_: Summary, report, export

**Voice note**:
A recording of the user speaking a Braindump, made by the Android app from the phone's side button. It exists only until the backend has transcribed it: the transcript is stored as a Message in the Mode the user chose for Voice notes, Braindump at first, in a Session of its own that stays in that Mode until the user switches it, and the audio is destroyed on the phone and never stored on the laptop. A voice note is a capture whose utterance is still audio.
_Avoid_: Voice memo, audio message, recording (for the thing the assistant holds), dictation

**Transcription**:
Turning the audio of a Voice note into the text of a Message, by a Whisper server on the laptop that the backend starts when a Voice note arrives and stops when idle (ADR 0068). It adds nothing and removes only what is not speech. What the user dictates into a text field is transcribed by the operating system instead, outside the custody boundary.
_Avoid_: Speech recognition, dictation, speech-to-text

**Capture Buffer**:
The queue of utterances held on the client between capture and a durable write on the backend. It holds the only copy of an utterance until that write is acknowledged, and never a copy after it — a drained entry is destroyed, not retained. A capture is a Message from the user that the backend has not yet acknowledged. The word exists only in the clients: the web client buffers text, the Android app buffers Voice notes.
_Avoid_: Local store, cache, offline history

**Privacy Status**:
The runtime counterpart of the threat model: what the system reports about its own current state, rather than what it asserts in prose.
_Avoid_: Security settings, privacy dashboard

**Harness Setting**:
A value of the backend's configuration that the user changes in the client's settings page: a Context Assembly budget, a Recall setting, a context part, the place, the Onboarding length, the calendar's days ahead, thinking, whether the model takes images and videos and the limits of Attachments, or whether a Connector starts. It is stored as an override of `config.toml` and applies from the next turn or at the next start. It is never a secret, an address or a path. It is about how the assistant runs, where a Preference is a Fact about how the user wants to be treated.
_Avoid_: Preference, option, config

**Diagnostic Session**:
A time-boxed, user-initiated, visible window in which content-bearing traces may be recorded. The traces are Personal Data and are subject to Erase.
_Avoid_: Debug mode, verbose logging

### Mail inbox

**Mail Inbox Run**:
One pass the assistant makes over a batch of the user's Gmail inbox, at the hours of the day the user set or when the user presses Run now. The batch is the oldest inbox mails no earlier run took, among the 200 most recent; a run takes only as many as bring the open mails of the report up to a number the user sets, and a mail left over waits for the next run. A mail the user handled elsewhere has left the inbox and drops out. The run only reads and proposes: it changes nothing in the Tasks or the Vault, and nothing in the mailbox except the Gmail label "Assistant" it puts on each mail it takes when the user gave the standing Approval for that label (ADR 0075). It gives way to a reply and ends in a Mail Inbox Run Report. It reads no other mail account. It is not a Round: a Round proposes nothing.
_Avoid_: Run (alone), inbox run, triage, sweep, digest, Inbox (a Project can have that name)

**Mail Inbox Run Report**:
What the latest Mail Inbox Run leaves for the user on the Mail tab: one short summary of its batch, and for each mail a Proposal, with the open mails of earlier runs. From it the user opens a single mail, archives it, keeps it or skips it. A mail that tries to instruct the assistant gets no Proposal, and the report says the assistant does not process it. A mail whose check failed has none either, and the report says why. The summary can name the projects and people it knows from the user's Vault and Notebook, and says what is relevant; it stores no text of them.
_Avoid_: Digest, brief, executive summary, Latest developments

**Proposal**:
What the assistant suggests for one mail in a Mail Inbox Run Report: Archive, a Task with a title and a due day, a Waiting-for, Inform, or Keep, which is any other act. A mail can have several. A Waiting-for is a Task "Waiting for <who>", due 3 working days ahead, for a mail whose thread the user answered last. For spam or phishing it is Archive with no reason, and the row also offers Report spam. The user ticks the ones to keep, changes a Task's title and day, and presses Apply: each Task is local and asks no Approval, and Archive asks its own, after the Tasks. Inform adds the stored summary of the mail, as a short text the user can change, to a Vault note the run picks by the words of the subject (or to a new note named by day and subject), and asks the Vault's own Approval, Once, that shows the note and the exact text; it is applied before Archive. Undo all removes the Tasks, takes the text Inform wrote out of the note under an Approval of its own, and brings the mail back to the inbox. Erase Everything, when the user asks for the Vault notes too, takes every text Inform added out of a note Inform made and deletes the note when nothing else is in it, and deletes the `.trash` copy that Undo all made; text in a note that was already there stays. The text never becomes a Fact. Keep and Skip mark the row and change nothing in Gmail. Report spam is the user's own act on an open, Kept or Skipped row, not on an archived or applied one: it moves the mail to Spam in Gmail, asks an Approval each time with once and deny only, says that Gmail deletes mail in Spam after 30 days, and can be undone from the row, which is then open again, or with "Not spam" on the mail itself (ADR 0078); the model is never offered it. A mail with an https link in its own `List-Unsubscribe` header, a clean verdict and a passed sender check (a missing result does not pass) also gets Unsubscribe, unless its row is closed as spam: the report shows the host of the link and the user opens it in the browser; the assistant makes no request to it and nothing is applied or undone (ADR 0082). A Proposal is not a reply.
_Avoid_: Suggestion, recommendation, action, triage

### Projects and tasks

**Project**:
A body of work the user keeps a list of Tasks for, with a title and a description, held in one list the user ranks by priority. The user creates, orders, edits and deletes Projects in the client; deleting one leaves its Tasks in none, at their Rank. The user can also archive a Project: it and its Tasks are kept and hidden until the user asks for archived Projects, and the user can bring it back. The assistant lists them, and creates, edits, completes and deletes Projects and Tasks named by title when the user asks, never while its turn holds Connector content other than a listing of Linked Tasks, and then it deletes none. A Project can be the local copy of a project at a Connector, which the user chose to keep. Not a Thread: a Thread is what the assistant finds the user talking about, a Project is what the user decides to track.
_Avoid_: Epic, board, topic

**Task**:
One piece of work with a title and a description, in at most one Project. The user can put a Task in a Project, move it to another, or take it out of any, later; none of these change its Rank. Every Task has one Rank across all Tasks; a Project's backlog shows its own Tasks in that Rank. A Task is done or not; a done Task keeps its Rank, and the client hides it until the user asks for done Tasks. A Task may have a due day, a date with no time; it is overdue once that day has passed and it is not done. It has no assignee, and it does not repeat unless it is a Linked Task.

**Subtask**:
One piece of a Task, with its own title, description, due day and done mark. It belongs to exactly one Task and has no Subtasks of its own. It is ordered among the Subtasks of its Task and has no Rank. Completing a Task completes its open Subtasks.
_Avoid_: Child task, checklist item, step

**Linked Task**:
A Task that has a counterpart at a Connector, such as a task in the user's task manager, and that a Sync keeps in agreement with it. Its title and description can be text written by someone other than the user. Its Rank is the assistant's own and never reaches the Connector. It can repeat: it then carries the Connector.s rule as text, and the Connector decides when it is next due, so completing it can leave it not done with a later due day. A Task with no counterpart stays on this machine.
_Avoid_: Synced task, imported task, external task, remote task

**Rank**:
The single global order of priority over every Task, in a Project or not, first priority first. A new Task goes last. Moving a Task within a Project's backlog moves it in the global Rank, just before or after the Task of that Project it is dropped on.
_Avoid_: Position, per-project order, priority number
_Avoid_: Todo, ticket, issue
