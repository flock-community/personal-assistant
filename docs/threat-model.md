# Threat model

What the assistant claims about privacy, and against whom. v0 may make a smaller claim than the final product. It may not make a false one. A property that does not hold yet is not claimed with a caveat. It stays in [What we do not yet claim](#what-we-do-not-yet-claim) until a mechanism exists.

## The claim

> Your data lives on hardware you control. Nothing leaves it unless you let it, and you can see everything that did.

This is a claim about custody, not about location. Custody is what lets an encrypted backup, a Connector such as the user's mail, or a later delegation to a remote model exist without making the sentence false. "Unless you let it" is an Approval, given in a control the model cannot trigger. "You can see everything that did" is a Disclosure for each thing that left. Both are enforced at one outbound port (ADR 0020). In v0 the behaviour on the laptop is stricter than the claim: nothing leaves it at all.

The claim no longer says "in a form anyone else can read". A Lookup sends search words to the Connector, and an Outward Act places content there, both in a form the Connector can read. What the claim keeps is that this happens only with the user's Approval, and that the user can see it afterwards.

"No telemetry" is not a second promise. It follows from the claim above.

## The protected asset

Every artefact the system holds about the user is Personal Data. That includes derived artefacts: the user's Messages, facts, embeddings, assembled prompts, replies, consolidation summaries and logs. There is no lower tier.

It also includes what the assistant holds about other people in the user's life. A fact about a colleague gets the same protection as a fact about the user.

An embedding of an intimate fact is the intimate fact. A debug log of context assembly holds the same content as the conversation. Tiering is where claims like this leak. One tier costs us casual logging, which the requirements forbid anyway.

The system holds audio in one case: a voice note that the Android app recorded (ADR 0056). The audio is Personal Data. It is in a file on the phone until the backend acknowledges it, and in the memory of the backend while a Whisper server on the laptop transcribes it. The laptop never writes it to a disk. Speech that the user dictates into a text field is transcribed by the operating system before it reaches the assistant (ADR 0003), and the system holds no audio of it.

## Adversaries

| Adversary | Disposition | Mechanism |
|---|---|---|
| A cloud provider or model provider reading your data | Defended | No model traffic leaves the machine. A single egress chokepoint enforces this (ADR 0002) |
| A model that tries to reach the network without a request from the user | Defended in the backend, mitigated in the model server | Weights open no connection; a program that acts on model output does. The backend refuses a tool call to a tool that is not on offer, and its HTTP clients reach only the Egress Allowlist, without redirects or an environment proxy. Each attempt is a Blocked Call the user can read. The model server runs offline and on loopback, but code it runs from a model repository is outside what the backend sees; an operating system firewall is the control for that (ADR 0031) |
| A thief with your laptop or phone | Reported, not defended | FileVault protects the laptop when it is on. The assistant reports whether it is, and requires nothing. The user's own database is encrypted with a key in the login Keychain (ADR 0030), so a thief who reads the disk without the login password reads cipher text; one who has the password has the Keychain too. On the phone, the capture buffer sits behind the device lock and nothing more |
| A coding agent working in the checkout, such as Claude Code | Mitigated, not defended | `make assistant` keeps the database in `~/.local/share/personal-assistant/`, outside the checkout, and listens on 18080. `make backend` uses `dev.db` and 8090. `.claude/settings.json` denies Claude Code's file tools the data folder and the key folder, and `CLAUDE.md` tells agents to keep away from them and from port 18080. The file is encrypted with SQLCipher (ADR 0030), so a read of it shows cipher text, and `make backend` refuses to open it. On macOS the key is in the login Keychain, and a program other than the backend that asks for it causes a prompt. An agent's shell commands still run with the user's permissions: they can call the API, run the backend binary, or read the key file on Linux. Secrets in `.env` sit in the checkout |
| Someone who obtains a copy of the data folder: a backup, a sync service, a copied disk image | Defended for the database | The database file is encrypted with SQLCipher and its key is not in the folder (ADR 0030). The Notebook folder is plain Markdown and is not covered |
| A future self who regrets what they said, or recall arriving at the wrong moment | Defended | Erase and Suppress, and provenance on every fact |
| A network attacker between client and backend | Inherited | Tailscale and WireGuard. The backend, the dev server and `vite preview` listen on loopback only, so the tailnet, through `tailscale serve`, is the only way in from another device. The backend has no authentication of its own |
| Another person on the tailnet | Non-goal | The backend has no authentication of its own, so a device on the tailnet reaches the whole assistant. We assume one person for each tailnet: the user's own devices and no shared node. When a tailnet is shared, Tailnet Lock and access rules for the machine come first, and authentication in the backend second |
| Another app on the Android phone | Mitigated | The app must take the assist action from the system, so any app can send it: that starts or stops a recording. The audio goes only to the user's assistant, and the other app reads nothing. Any app can also share text to the app: the text waits in the composer until the user sends it (ADR 0045) |
| Script in the client's page, in the Android app | Mitigated | The WebView offers the app's bridge to the assistant's origin only, and to no frame inside the page. The page cannot move the app to another address: the app asks the user in a dialog of its own (ADR 0045) |
| A Connector provider, such as Google for the user's mail | Disclosed, outside the custody boundary | The provider already holds the user's mail. It learns what each Lookup asks for and receives each Outward Act. Nothing is sent without an Approval, and each send is a Disclosure the user can read (ADR 0020). The Gmail token has the `gmail.modify` scope, which Google also lets send and delete mail. The Connector's tool allow-list (search, read, list labels, apply and remove labels, archive and move back to the inbox, `report_spam` and `unreport_spam`, and `label_assistant`, which applies the one label "Assistant" and creates it when it is missing; only a Mail Inbox Run calls it, and the model is not offered it) and the Approval for each change are the only controls against sending or deleting: the token itself does not prevent either. Archive reaches INBOX only, through its own two tools (ADR 0066). The Mail Inbox Run is the one background pass that writes to Gmail: only after the user gave the standing "always" Approval for `label_assistant`, it puts the label "Assistant" on each mail it takes, and creates that label once. The tool takes a mail id and no label name, so neither the model nor text in a mail chooses what is written; each call is a Disclosure, and Gmail learns which mails the run took (ADR 0075). Report spam and its undo, the mailbox write that adds and removes the label SPAM, are two more tools, for buttons only: the model is not offered them, a call it makes is a Blocked Call, and the client starts one from a press in a Mail Inbox Run Report or "Not spam" in the reading pane. The client asks an Approval with once and deny only, never always, and the backend writes a Disclosure before each call; the backend does not tie an answer to an earlier question, so a local client that is not a browser, and passes the origin check, can send one, as for archive (ADR 0066); the tools take a mail id and no label name, and the Connector still refuses to trash or delete. A wrong report can make Gmail filter that sender's later mail, which the assistant cannot see or undo, and Gmail deletes mail in Spam after 30 days (ADR 0078). A button act in the Mail tab offers "always" only for a mail the check did not flag and whose sender check did not fail, and a button's "always" never covers a call the model makes. Move to inbox is refused by the Connector for a mail in Trash, Spam or Drafts, and the user is told that nothing was changed. A mail address the user gave a Relation reaches Gmail as a search query only from the Mail tab's Lookup, opened by the user's press on "Mail" on the People page, or by a reload of the address that press made (`#/mail?q=`) (ADR 0034, ADR 0072). A Thread's title, which Gmail does not know, reaches Gmail as a search query the same way, from "Search mail for <title>" in the Notebook view; opening the Notebook view sends nothing. Neither asks an Approval or writes a Disclosure, as for a search the user types, and nothing about the search is stored |
| Text in a Connector's content that tries to instruct the assistant (prompt injection) | Defended for Outward Acts, mitigated for replies | While the model's context holds Connector content, in this turn or in a stored result still in part 5, every Outward Act asks for an Approval again, whatever was approved before. The content reaches the model marked as data, which the model may ignore (ADR 0020 amendment, ADR 0021). Mail text also reaches the local model on the one-shot summary and verdict path (ADR 0038), in the background only after the user switches the prefetch on, marked as data by the same wrapper and with no tools on offer; the verdict is a hint for the user and controls nothing. The triage proposal (ADR 0066) is a third such path: asked on demand only, for a mail the verdict does not flag, outside any Session, marked as data and with no tools on offer. The proposal is only shown and starts nothing; each of its buttons is the user's own act, and Archive asks for its Approval. A Round (ADR 0040), only after the user switches Rounds on, sends the notes the user changed, the note tasks in them and the next day of the calendar to the local model in the background, and, only after the user also switches its mail source on, the headers and the snippet or stored summary of the newest inbox mails, which it reads with a fixed query and no Approval. All of it sits between markers its text cannot close, with no tools on offer. Injected text can at worst skew the Latest developments the Round writes. A turn reads them between their own markers as data, Extraction does not read them, and while they were written from mail they count as Connector content, so every Outward Act in that turn asks for an Approval again. A Round asks for no Approval and makes no Outward Act. A Mail Inbox Run (ADR 0074), only after the user switches it on, is a fourth such path: it reads the newest inbox mails through the Connector with no Approval, sends each to the local model between the same markers with no tools on offer, and stores a Proposal (Archive, Keep or a Task with a title and a due day) with its reason, a summary of the batch and the ids of the mails it took. It also reads the Sent folder once with the fixed search `in:sent` to find the threads the user answered last (ADR 0076). The title and the day are model text made from a stranger's mail: the user sees and can change them before Apply, a title is cut to one line of 120 characters, the Task's description holds only the link to the mail, and a mail that instructs the assistant gets no Proposal. A Task is local and made on the user's press; once made, it is a Task like any other, and a later turn reads its title as the model reads any Task: a listing that holds a Task a run made is Connector content, as a listing of Linked Tasks is, because the title is text of a stranger's mail (ADR 0076). It makes no Outward Act and writes no Disclosure, except the label "Assistant" it puts on each mail it took under the user's standing Approval, which writes a Disclosure for each call and sends the mail id only (ADR 0075); a Proposal is only shown, and each button on it is the user's own act that asks its Approval. A model listing of Linked Tasks is Connector content too (ADR 0048). While the context holds any Connector content, each write of a task tool (create, change, complete, archive or delete a Task or Project) asks for an Approval Once, with a line that says what it does, and runs only when the user approves (ADR 0065). The listing asks nothing. A reply can still carry injected text, and so can a Markdown image link in it (see "Remote resources in replies" below) |
| The operating system dictation layer | Disclosed, outside the custody boundary | See below |
| Someone at your unlocked screen, such as a housemate or a borrower | Non-goal | — |
| Legal compulsion, such as a subpoena or a border search | Non-goal | — |
| Malware running with your privileges | Non-goal | — |

The three non-goals are stated so that nobody assumes otherwise. A single-user assistant cannot defend against malware that runs as root on the same machine. The other two are out of reach for a tool hosted on a personal laptop.

### The custody boundary

The assistant claims custody over everything its own code touches, on the user's own devices. There are two such devices: the laptop that runs the backend, and the phone that holds the capture buffer. Against a laptop that sleeps overnight, the phone holds the only copy of a capture for hours (ADR 0010).

Transcription of a voice note is inside the boundary: the Android app records it, and a Whisper server on the laptop, on loopback, transcribes it (ADR 0056). The audio travels from the phone to the laptop over the tailnet only.

Transcription of dictated text is outside the boundary. The operating system dictation layer handles that speech. The assistant cannot observe it, control it, or make any claim about it.

The operating system is part of the trusted computing base, as it is for the keyboard, the disk and process memory. The dictation layer is listed separately because it is a network-connected service, and a sceptical reader should be told that rather than find it.

What the vendors document, as of September 2026:

- **iOS.** Apple states that where on-device dictation does not apply, "the things you dictate are sent to and processed on the server." Dutch is an on-device dictation locale, and on-device dictation needs A12 hardware or later. Dutch or English dictation on a recent iPhone is therefore local. Two limits remain: on-device status is a configuration fact with no per-dictation signal to the user or the app, and Apple documents nothing about mixed Dutch and English speech.
- **Android.** Google's on-device voice typing covers Pixel 6 and later, in six languages. Dutch is not one of them. Other offline recognition needs a language pack that the user installed. Manufacturers may replace the recogniser. Google publishes no retention statement for audio that Gboard sends to its servers, and the absence of a policy is not a guarantee. Gboard's "Fix it" and detailed-edit features upload the full text of the input field, which sends conversation content off the device by a route that has nothing to do with transcription.
- **Both.** Neither vendor reports the recognition path, to the user or to the app, for a given request. Human review of dictation-class audio happened at both: Apple ran a programme named "Improve Siri and Dictation", and the 2019 Google reviewer leak was Dutch-language Assistant audio, stopped after an urgency procedure by the Hamburg data protection authority. The current controls are policy commitments. No independent traffic analysis of keyboard dictation exists to check them against.

## What we claim as of v0

Each line has a requirement below that backs it.

1. No third party receives your data from the laptop, because nothing leaves it.
2. Nothing you say to the assistant is written to a log.
3. When you erase something, it is destroyed.
4. You can stop the assistant raising a subject without destroying the memory of it.
5. You can read everything the assistant could recall about you, and where each piece came from.
6. The system reports the state of its own protections instead of asserting that they hold.
7. You can take a person out of the assistant's recall without destroying your own memories of them.
8. Nothing leaves the laptop without your Approval, and you can read a Disclosure for everything that did.

The v0 tracer bullet (`docs/spec/v0-tracer-bullet.md`) is the first build that stores Facts. It has no Erase, no Suppress, no Audit Export and no Privacy Status, so it makes claims 1 and 2 only. Claims 3 to 7 hold from the slice that ships the feature behind each one. Claim 1 holds until the first Connector ships. From that slice, claim 8 replaces it.

Erase of a Fact is built (ADR 0013, requirement 8): the user finds Facts by their own words and confirms the exact list in the client. Erase destroys the fact row, its full-text index entry and its embedding, erases and derives again the Thread summaries made from it, and writes again or deletes the Notebook pages that cite it, before it returns. Claim 3 is still not made: Erase does not reach the source Message yet, so requirement 6 does not hold. See [What we do not yet claim](#what-we-do-not-yet-claim).

Erase Subject is built (ADR 0033, requirement 11): the client lists the facts about the person and the link facts that name them, and the backend destroys exactly that list and the Relation row in one transaction, or nothing when the person holds a fact the list did not show. The facts about the user that mention them are not listed yet. A rename of a Relation rewrites the name in place and keeps no copy of the old name in the database; the Statements that carry the misheard name stay until the user Corrects them.

Erase Everything is built (ADR 0041): the user types a word in the client, and the backend destroys every Session with its Messages, every Fact with its full-text entry and embedding, every Thread summary, Relation with its mail addresses, request for an Approval, Disclosure, Connector exchange and Blocked Call, every Project, Task and Subtask, every stored mail summary, verdict and draft, the log of the sweeper and prefetch runs, and every Round with its Latest developments in one transaction, and every file the assistant owns in the Notebook folder. It waits for the work under way, so no reply, Extraction, summary, page or Latest developments written from what it read before is stored after it. It reaches the source Messages, so after it nothing the user said is held. It does not reach the copies listed under [What we do not yet claim](#what-we-do-not-yet-claim).

## What we do not yet claim

- **Encryption at rest beyond the database.** The user's own database is encrypted (ADR 0030). The Notebook folder, the backend's log in `~/Library/Logs`, `.env` and the phone's capture buffer are not. `dev.db` is plain by design and must hold development data only. FileVault is reported, not required.
- **That the key survives.** Without its Keychain item or key file the database cannot be read. The assistant keeps no second copy of the key; the user saves one.
- **That a plain database left no trace.** Encrypting a plain database in place replaces the file, but the blocks of the old file stay on the disk until the file system reuses them. Only FileVault covers them.
- **Anything about a remote model provider.** There is no provider today, so today's claim is the stronger one. A delegation claim needs two things first: a rule for what may cross, and disclosure for each delegation.
- **Custody of transcription of dictated text.** See the custody boundary above. A voice note from the Android app does not pass through the dictation layer (ADR 0056). On iOS with Dutch or English on A12 hardware or later we believe it holds. On Android with Dutch we believe it does not. The app cannot verify either.
- **Erasure of the Message a Fact came from.** Erase destroys the Fact, not the Message the user said it in. That Message stays in its Session, in the Audit Export and in the verbatim turns of a Session that is still open, and a Page edit's Message can state the Fact again (ADR 0025). Claim 3 waits for Erase to reach the source Message (requirement 6).
- **That the find step finds every match.** The find step searches the Statements by keyword and by embedding, superseded Facts included. A Fact it misses stays in the store, and the confirmation shows only what it found (ADR 0013).
- **Erasure of copies you made.** Audit Exports and your own backups are out of reach. The Notebook itself is computed on read and holds no copy. The Notebook's pages (ADR 0025) that cite an erased Fact are written again before Erase returns, so the pages the backend keeps lose it, but copies made from the vault are out of reach: Obsidian Sync, Obsidian's file recovery snapshots, git and backups, and a page whose `owned-by` line you removed.
- **Erasing every trace of a person.** Erase Subject destroys the facts whose subject they are. It does not destroy facts about you that mention them. Those are your own memories, and you delete them one at a time. The system lists them for you.
- **Anything owed to people who are not the user.** See [Subjects who are not the user](#subjects-who-are-not-the-user). A claim here needs three things first: provider-side processing of any kind, which is what ends the household exemption; a route by which a subject could learn what is held, which needs provider-side identity; and telling the user plainly that under that exemption the obligations are theirs.
- **Mid-conversation erasure.** Erase takes effect at the next turn's context assembly, not within the turn in flight.
- **That a typed capture leaves the device while the app is closed.** The capture buffer of the web client drains only in the foreground (ADR 0010). The Android app sends its voice notes in the background, when the operating system runs its work (ADR 0056). An erase of a queued capture waits for the next app open, as the capture itself does. We claim that the capture survives. We do not claim when it departs.
- **That the capture buffer of the web client stays out of backups.** The Android app excludes its voice notes from the device backup and from device transfer (ADR 0056). A web page cannot exclude its storage from iCloud backup or from Android backup. The browser and the operating system decide, and the page cannot read their decision. Until the backend acknowledges a capture, a copy may sit in the user's device backup, outside the custody boundary. If the backup service can read that backup, a third party holds the capture. This is why claim 1 names the laptop and not the phone. The claim returns with a native client or a native capture shim (ADR 0009), which can set the backup-exclusion attribute on the buffer's storage.
- **That the Android keyboard does not learn from what you type.** A native Android input field can set `IME_FLAG_NO_PERSONALIZED_LEARNING`, which asks the keyboard not to learn from its content. A web page has no attribute that sets it, so the PWA cannot send the signal. The flag is advisory in any case and does not stop server-side transcription. A native client can set it. iOS has no equivalent.
- **Erasure of what a Connector received.** Erase destroys what the assistant holds. It does not reach the search words a Lookup sent or what an Outward Act placed with the Connector. The Disclosure says what was sent, and it stays until the user erases it.
- **Protection of the Connector credential.** The Gmail client secret and refresh token sit in plain text in a `.env` file on the laptop (ADR 0022). Anyone who copies that file can read the user's whole mailbox from anywhere. Since labels shipped (PER-119) the token has `gmail.modify`, so that person can also send, label and delete mail as the user. This needs an update before any other user runs the assistant.
- **That injected text does not mislead a reply.** The model reads Connector content marked as data, and may still follow an instruction inside it in what it says. The Approval gate limits what such text can make the assistant do outside the machine, not what it says.
- **Remote resources in replies.** A reply can reference an image at an attacker's URL, for example Markdown that injected text made the model write. A client that loads it sends a request to that address, and the address can carry what the model put in the URL. The client must not load remote images from model text. This is being fixed in the client (PER-116). Until then the assistant does not claim that a reply cannot send data out.
- **That the model server opens no connection.** The backend's own clients reach only the Egress Allowlist, and `make serve` starts the model server offline (requirements 20 and 21). Code that the model server runs, such as Python from a model repository loaded with `trust_remote_code`, or an action in oMLX's dashboard, can still open a connection, and the backend does not see it. Only an operating system firewall stops that (see [Keeping the model server off the network](#keeping-the-model-server-off-the-network)).
- **That the user sees every Blocked Call in the client.** The backend stores them and serves them at `/blocked-calls`. Privacy Status does not show them yet, and the Audit Export does not include them yet.
- Defence against the three non-goals above.

## v0 requirements

**Logging and diagnosis**

1. No log line contains a Message or memory content. Observability uses identifiers, counts and timings, from the first commit.
2. A Diagnostic Session is the only route to traces that carry content. The user starts it, it is time-boxed, it is visible while it runs, and it expires by itself. Its traces are Personal Data and Erase reaches them. Redacting log sinks are rejected: redaction of free-form personal speech fails on the unusual content that matters most.

**Capture**

3. The client holds a capture buffer. In the web client it holds text only. In the Android app it holds voice notes as audio files, in storage that the device backup does not copy, and no voice note is shown or played back on the lock screen (ADR 0056). It is bounded, and an entry is removed when the backend acknowledges a durable write. Until then it holds the only copy, which against a sleeping laptop is hours (ADR 0010).
4. Erase reaches the buffer. A queued capture is destroyed at the next app open, which is the earliest moment the client is reachable. The buffer holds plain text in IndexedDB behind the device lock, with no application-level encryption.

**Memory**

5. Two verbs, with different effects. Supersede closes a fact's validity interval and keeps the history, and that history is part of the product. Erase destroys (ADR 0001).
6. Erase reaches the fact row, its full-text index entry, its embedding and its source Message, synchronously. Consolidation artefacts derived from an erased fact are erased and derived again. They are never edited in place, because a model wrote them and cannot edit them precisely.
7. Suppress is a state that context assembly reads. A suppressed fact stays stored and stays in the Audit Export, and never enters a conversation again. Without it, the only protection against untimely recall is destruction, which would punish the user for having been honest with the assistant.
8. The user can ask for Erase in a Session. The model only proposes the matching Facts. The user confirms in the client, in a control that the model cannot trigger (ADR 0013).

**Subjects who are not the user**

9. Every fact carries a Subject, which is who the fact is about. The Subject defaults to the user. A Relation is an addressable entity with a stable identity. The assistant does not resolve entities automatically: two spellings of one person stay two subjects in v0, which is an accepted defect labelled throwaway (ADR 0007).
10. The write path refuses a fact whose provenance is `inferred` and whose subject is not the user. Consolidation forms inferences about the user only. This does not limit the conversation: the assistant may reason about a person and let that shape a reply, and the reasoning is not stored. What the user asserts about someone is unrestricted, whatever it contains.
11. Erase Subject destroys every fact whose subject is that person, and the Relation row, synchronously and under requirement 6. It leaves no dangling subject reference. Facts about the user that mention them are listed, not destroyed.
12. Suppress Subject reaches further than Erase Subject. It covers every fact whose subject they are and every fact that mentions them, because it destroys nothing and the user can undo it.

**Exposure**

13. The Audit Export contains live facts with provenance, validity interval and source thread; supersession history; suppressed items; inferences; and erasure tombstones that carry no content. Inferences are included because the assistant may let an inference shape a reply, and the user cannot audit what they are never shown. Each Session's transcript is included, every Message in order, on a page of its own: a Message with no Statement under it is a missed extraction, and the export cannot show that without the Message. Thread and Subject pages list Facts only, so the transcripts do not bury the rest. The export can be grouped by Subject, which costs nothing once every fact carries one and is the whole of the export story for Relations.
14. The Notebook is a wiki that the model writes from facts (ADR 0025). Each page records the facts it was written from, its page sources, and only facts whose provenance is `asserted` or `confirmed` are sources. Erase and Correct release the fact from every page that cites it, and those pages are written again from their sources alone before Erase returns; a page the model cannot write again is deleted. Inferred facts and suppressed facts are no page's source, and no page signals that either exists. A page is model-written text, so it can state what no source states; the Audit Export is the check. A Page edit is read back as a Message and enters recall only through Extraction. Its text is treated as content the user did not type in the Session. The Audit Export is the only surface that hides nothing. A Topic Digest is a Notebook page scoped to one topic and follows the same rules.
15. Every fact carries a Statement, which is its canonical sentence, written when the fact is extracted. This is the only point at which a model may rephrase the user, and its scope is fixed: grammar, disfluencies and deixis. Nothing is added, characterised or merged. The one later rewrite is Correct, when the user says the Statement is wrong about what they said; it may take the corrected wording from the user's correcting Message and nothing else (ADR 0014). The Audit Export pairs every Statement with its verbatim Message, and a corrected Statement with both Messages, which is what makes the rewriting auditable.

**Egress and state**

16. All model traffic passes through a single egress chokepoint, including the local adapter (ADR 0002). Every call to a Connector passes through the same port (ADR 0020).
17. Privacy Status reports disk encryption, whether reachability is Tailscale-only, where the chokepoint points, whether a Diagnostic Session is running, how many captures are pending on this device, and whether the browser granted persistent storage for them. It turns "prove it" from a conversation into a screen. Once a Connector exists, it also lists the Disclosures and the standing Approvals, each of which the user can revoke.
18. No call leaves through the port without an Approval for that exact request. The model can ask for one, and the user gives it in the client, in a control the model cannot trigger. In a turn that read Connector content, an Outward Act needs a new Approval, even one approved "always" (ADR 0020). A button act in the client (ADR 0066) is answered in the same request that sends it; the backend decides the choices it offers on each request and stores no pending request, and an "always" given to a button is never read for a model call.
19. Each call that leaves through the port writes a Disclosure before it is sent; a button act writes one without a Session. A Disclosure is a stored record, never a log line (requirement 1). It appears under the reply that caused it, in Privacy Status and in the Audit Export.
20. Every HTTP client of the backend is built by one egress module, over the Egress Allowlist: the origins of the configured model servers, of the transcription server and of the calendar address. A request to any other origin is not sent. No client follows a redirect or reads a proxy from the environment. The install of Whisper (ADR 0068) runs Homebrew or `git` and `cmake`, and `curl`, which reach Homebrew or GitHub and Hugging Face on their own, outside the allowlist; only the Install button in Settings starts them, and the backend keeps a model only when its size and SHA-256 match the list it ships. A tool call the model makes to a tool that is not on offer is refused. Each refused request and each redirect to another origin is a Blocked Call, a stored record the user can read and erase, never a log line (ADR 0031).
21. The model server runs offline: `make serve` starts it on loopback with the Hugging Face hub, telemetry and oMLX's MCP config switched off by environment. Downloading a model is a separate step that the user starts (ADR 0031).

### Keeping the model server off the network

The backend cannot stop a connection that another process opens. Model code from a repository (`trust_remote_code`), a
dependency of the model server or an oMLX dashboard action runs in the model server's process. To deny that process
everything but loopback, use the operating system:

- **macOS.** A per-process firewall, such as LuLu (free, open source) or Little Snitch. Deny all outbound connections
  for the oMLX process (`omlx`, and the Python interpreter under `$(brew --prefix omlx)/libexec/bin/`) and for
  `llama-server`. Allow them only while `make download` or `hf download` fetches a model, which runs as `hf`, not as
  the server. macOS `pf` filters by address and port, not by process, so it fits a dedicated user account rather than
  a process.
- **Linux.** Run `llama-server` as a dedicated user and drop that user's outbound traffic except to loopback with an
  `nftables` rule on `meta skuid`. OpenSnitch is a per-process firewall in the style of LuLu.
- **oMLX settings.** Turn MCP off in the oMLX dashboard. `make serve` does not pass `OMLX_MCP_CONFIG`, but oMLX also
  reads an MCP config saved in its own settings. The backend refuses and records any tool that oMLX adds, so this
  stops the attempt one step earlier.

The assistant does not claim this layer. It is guidance until the desktop app or `install.sh` can set it up.

### The update channel of the packaged app

The packaged Linux app (ADR 0079) replaces itself with the AppImage of the latest release when the user chooses Update
(ADR 0082). What holds:

- **Who can ship code.** Whoever holds the updater's private key and can publish a release can run code of their
  choice, with the user's database key and mail token in reach, on every installed app at its next Update. The key is
  the GitHub secret `TAURI_SIGNING_PRIVATE_KEY`, with its password in `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Anyone who
  can change the release workflow or read those secrets holds it. A copy outside GitHub, kept to sign by hand, must be
  kept as carefully as the secret.
- **What the app checks.** The updater reads `latest.json` over HTTPS from the endpoint in
  `desktop/src-tauri/tauri.appimage.conf.json`, downloads the AppImage it names and installs it only when the AppImage's
  minisign signature matches the public key built into the running app, and when the version in the signature is the
  version `latest.json` announces (`requireSignedVersion`), so an older signed AppImage cannot pass as a newer one. A
  changed `latest.json` or AppImage without the private key is refused. The app updates only when the user chooses
  Update; a check only reports that a newer version exists.
- **What the app does not check.** A stolen key cannot be revoked in installed apps: a new public key reaches them only
  through an update signed with the old key. Someone who can replace `latest.json` can withhold an update, so an
  installed app can stay on an old version without knowing.
- **Reach.** The endpoint is a GitHub release of a private repository. An app outside the team cannot read it, so the
  check fails there until the releases are published where the app can read them without a token.

## Subjects who are not the user

Every adversary above is someone the user is protected from. The people held in Relations are not adversaries. They are Subjects of Recall and not parties to it. They never consented, and they cannot invoke anything in this document.

This section makes them no promises. The project cannot make any: it cannot notify them, authenticate them, or serve them. Requirements 9 to 12 buy a foundation rather than a right. We adopt the structure now because we cannot add it later, so that the user can act decently toward the people in their life and so that a claim becomes possible.

Two things follow, and they are why this is not simply deferred.

**The line is provenance, not subject matter.** The tempting rule is that a Relation may hold a name and a tie but not health, opinions or conflicts. That rule cannot be built and would be wrong. It cannot be built because enforcing it needs a classifier between the user and their own memory, which would be wrong in both directions and would refuse to record that their mother has an appointment on Thursday. It would be wrong because under custody the system does not censor its owner. What separates the two cases is who worked the fact out, which is a field every fact already carries.

**The user leads, and a Relation cannot confirm anything.** The user talks about other people and about companies. The assistant takes the user at their word: what the user says about someone is stored with that person as its Subject and with provenance `asserted`, and the assistant does not weigh it, check it or soften it. If a later Message contradicts an earlier one, the assistant can say so, and the user decides which stands.

A Relation never uses the assistant. They never see what is held about them and can never confirm or correct it. This is why requirement 10 refuses an `inferred` fact about them at the write path. Nobody could ever correct such a fact, so it would shape the assistant's view of a real person for as long as the store exists. The refusal covers what the assistant works out. It never covers what the user says.

**When this stops being enough.** Under the GDPR household exemption, the user's own note-keeping is exempt. Recital 18 states that the Regulation still applies to whoever provides the means, and WP29 Opinion 5/2009 settled that the provider is never exempt. Today there is no provider-side processing at all, which is the position this architecture already occupies. It ends the moment anything leaves the machine, which is the same trigger as custody and egress: it fires when the chokepoint of ADR 0002 points off-machine. The preconditions are listed under [What we do not yet claim](#what-we-do-not-yet-claim).

## Amendments this document makes to PER-9

- "Memory exposure in v0 is a read-only export" becomes a read-only export and an erase that the user confirms outside the model (ADR 0013). The v0 tracer bullet ships without Erase. Erase of a Fact has shipped since; the erasure claim waits until Erase reaches the source Message.
- "Sparring shape: voice in, text out" becomes text in, text out. Voice never enters the system (ADR 0003).
