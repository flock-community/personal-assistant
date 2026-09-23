# Threat model

What "private and trustworthy" formally asserts, and against whom. The governing rule is that v0 is allowed a *smaller* claim but never a *false* one: a property that does not hold yet is not claimed with an asterisk, it sits in [What we do not yet claim](#what-we-do-not-yet-claim) until a mechanism lands.

## The claim

> Your data lives on hardware you control. Nothing leaves it in a form anyone else can read.

That is **custody**, not mere locality — the distinction matters because it is what lets an encrypted backup, or a future delegation to a remote model, exist without breaking the sentence. In v0 the behaviour is stricter than the claim: nothing leaves at all.

"No telemetry" is not a separate promise. It is a consequence of the one above.

## The protected asset

Every artefact the system holds about the user is **Personal Data**, derived artefacts included: utterances, facts, embeddings, assembled prompts, replies, consolidation summaries and logs. There is no lower tier.

That includes what the assistant holds about **other people in the user's life**. A fact about a colleague is not a lesser artefact because its subject is not the user — it is Personal Data under the same single tier, and every protection below applies to it unchanged.

An embedding of an intimate fact is the intimate fact, and a debug log of context assembly is the most intimate document in the system. Tiering is where claims like this leak, and the only thing uniformity costs is casual logging — which is forbidden below anyway.

The system holds **no audio**: speech is transcribed by the OS before it reaches the assistant (ADR-0003).

## Adversaries

| Adversary | Disposition | Mechanism |
|---|---|---|
| A cloud provider or model provider reading your data | **Defended** | No model traffic leaves the machine; enforced at a single egress chokepoint (ADR-0002) |
| A thief with your laptop or phone | **Reported, not defended** | FileVault defends the laptop when on; the assistant reports whether it is, and requires nothing. On the phone, the Capture Buffer is behind the device lock and nothing more |
| A future self who regrets what they said, or recall arriving at the wrong moment | **Defended** | Erase and Suppress; provenance on every fact (PER-10) |
| A network attacker between client and backend | **Inherited** | Tailscale/WireGuard (PER-9 premise) |
| The OS dictation layer | **Disclosed, outside the custody boundary** | See below |
| Someone at your unlocked screen — housemate, borrower | **Explicit non-goal** | — |
| Legal compulsion: subpoena, border search | **Explicit non-goal** | — |
| Malware running with your privileges | **Explicit non-goal** | — |

The three non-goals are stated so nobody assumes otherwise. A single-user assistant that claimed to defend against malware holding root on the same box would be lying, and the other two are out of reach for a laptop-hosted personal tool.

### The custody boundary

The assistant claims custody over everything its own code touches, on the user's own devices. That is two devices, not one: the laptop that hosts the backend, and the phone that holds the Capture Buffer, which against a sleeping laptop holds the only copy of an utterance for hours (ADR-0010). **Transcription is outside that boundary.** Speech is handled by the OS dictation layer, and the assistant cannot observe, control, or make any claim about it.

The general form of this is unremarkable — the OS is necessarily part of the trusted computing base, as it is for the keyboard, the disk and process memory. It is called out anyway because the dictation layer is a *network-connected* OS service in a way the keyboard and the disk are not, and a sceptical reader is entitled to be told that rather than left to find it.

What the vendors document, as of September 2026:

**iOS is the stronger platform for this claim.** Apple states plainly that where on-device dictation does not apply, "the things you dictate are sent to and processed on the server." Dutch (NL) is listed as an on-device dictation locale, and on-device requires A12 hardware or later — so ordinary Dutch or English dictation on a modern iPhone is genuinely local. Two caveats survive: on-device status is a *configuration* fact with **no per-utterance signal** to the user or the app, and Apple documents nothing about how mixed Dutch/English speech is handled.

**Android is the weak case, and specifically weak for Dutch.** Google's on-device advanced voice typing covers Pixel 6 and later in six languages, and **Dutch is not among them**. Offline recognition otherwise depends on a language pack the user has opted into, OEMs may replace the recogniser entirely, and Google publishes **no retention statement** for audio sent to its servers for Gboard transcription — the absence of a policy is not a guarantee. Separately, Gboard's "Fix it" and detailed-edit features upload "the full text from the input field", which is conversation content leaving the device by a route unrelated to transcription.

**Neither vendor exposes the recognition path**, to the user or to the app, on a per-request basis. The historical record is that human review of dictation-class audio was real at both — Apple's programme was named "Improve Siri and Dictation", and the 2019 Google reviewer leak was specifically Dutch-language Assistant audio, curtailed only after a Hamburg DPA urgency procedure. The current controls are policy commitments, not technical guarantees, and no independent traffic analysis of keyboard dictation exists to check them against.

## What we claim as of v0

Each line below is backed by a requirement in the next section.

1. No third party receives your data, because nothing leaves the machine.
2. Nothing you say to the assistant is written to a log.
3. When you erase something, it is destroyed — not hidden, not merely invalidated.
4. You can stop the assistant raising a subject without having to destroy the memory of it.
5. You can read everything the assistant could recall about you, and where each piece of it came from.
6. The system tells you the state of its own protections rather than asserting they hold.
7. You can take a person out of the assistant's recall entirely, without destroying your own memories of them.

## What we do not yet claim

- **Encryption at rest.** FileVault is reported, not required, and there is no application-level encryption — on the laptop's store or on the phone's Capture Buffer. The day this runs anywhere but the owner's own laptop, custody needs app-held keys; the `MemoryPort` seam (PER-12) is where that swap happens.
- **Anything about a remote model provider.** There is no provider today, so today's claim is the stronger one. Preconditions for a delegation claim: the boundary rule (out of scope per PER-9) and per-delegation disclosure.
- **Custody of transcription.** See the custody boundary above. On iOS with Dutch or English on A12+ hardware this is believed to hold; on Android with Dutch it is believed not to. Neither can be verified from inside the app.
- **Erasure of copies you made.** Audit Exports, rendered Notebook folders and backups you have taken are outside the system's reach. The Notebook itself is computed on read and holds no copy, but a folder the user has asked for on disk is a copy like any other.
- **Erasing every trace of a person.** `Erase Subject` destroys the facts whose subject they are; it does not destroy facts about *you* that mention them. Those are your own memories, and destroying them is a decision you make one at a time. They are listed for you, not swept.
- **Anything owed to people who are not the user.** See [Subjects who are not the user](#subjects-who-are-not-the-user). Preconditions for a claim here: any provider-side processing existing at all — sync, a hosted model, telemetry — which is what flips the household exemption and makes the provider a processor; a route by which a subject could learn what is held, which is unreachable without provider-side identity; and telling the user plainly that under that exemption the obligations are *theirs*.
- **Mid-conversation erasure.** Erase takes effect at the next turn's context assembly, not within the turn in flight.
- **That a capture leaves the device while the app is closed.** The Capture Buffer drains only in the foreground (ADR-0010), so an erase of a queued utterance, like the utterance itself, waits for the next app open. Durability of the capture is claimed; timeliness of its departure is not.
- Defence against the three non-goal adversaries above.

## v0 requirements

**Logging and diagnosis**

1. No log line contains an utterance or memory content. Observability is built on identifiers, counts and timings from the first commit.
2. A **Diagnostic Session** is the only route to content-bearing traces: user-initiated, time-boxed, visible while active, auto-expiring. Its traces are Personal Data and are subject to Erase. Redacting log sinks are rejected — redaction of free-form personal speech fails precisely on the unusual content that matters.

**Capture**

3. The client holds a text-only **Capture Buffer**, bounded, retained only until the backend acknowledges a durable write, which destroys the entry. Until then it holds the only copy, which against a sleeping laptop is hours (ADR-0010).
4. The buffer is explicitly excluded from iCloud and system backup. Default inclusion would be a plain custody violation.
5. **Erase reaches the buffer.** A queued utterance is destroyed at the next app open — the earliest moment the client is reachable at all. The buffer is plaintext in IndexedDB behind the device lock; there is no application-level encryption there either.
6. Android input fields set `IME_FLAG_NO_PERSONALIZED_LEARNING`. It is advisory and does not stop server-side transcription, but it is the correct signal to send and costs one attribute. No iOS equivalent exists, and detecting dictation via a custom `UITextInput` conformer is deliberately not done — it would be fragile code yielding a flag that still cannot reveal the recognition path.

**Memory**

7. Two distinct verbs. **Supersede** closes a fact's validity interval and keeps the history — that history is the product. **Erase** destroys (ADR-0001).
8. Erase reaches the fact row, its full-text index entry, its embedding and its source utterance, synchronously. Consolidation artefacts derived from an erased fact are **erased and re-derived, never patched** — an LLM-written summary cannot be surgically edited.
9. **Suppress** is a state consulted at context assembly: retained, exportable, never re-entering a conversation. Without it, the only protection against untimely recall is destruction, which would make the system punish the user for having been honest with it.
10. Erase and Suppress are invoked **out of band** — a maintenance command, not the sparring conversation. This keeps PER-9's "no conversational memory mutation in v0" intact, and suits an act that should feel weighty.

**Subjects who are not the user**

11. Every fact carries a **Subject** — who it is about — defaulting to the user, and a Relation is an addressable entity with a stable identity. Automatic entity resolution is deliberately not built: two spellings of one person stay two subjects in v0, an accepted defect labelled throwaway (ADR-0007).
12. A fact whose provenance is `inferred` and whose subject is not the user is **refused at the write path**. Consolidation forms inferences about the user only. This does not constrain the conversation — the assistant may still reason about a person and let that shape a reply; the reasoning simply never persists. What the user *asserts* about someone is unrestricted, whatever it contains: it is their memory of their own life, and a system that vetted it by content would be censoring its owner.
13. **Erase Subject** destroys every fact whose subject is that person and the Relation row itself, synchronously and under requirement 8, leaving **no dangling subject reference**. Facts about the user that merely mention them are listed, never swept.
14. **Suppress Subject** reaches further than Erase Subject — every fact whose subject they are *and* every fact mentioning them — precisely because it is reversible and destroys nothing.

**Exposure**

15. The **Audit Export** contains live facts with provenance, validity interval and source thread; supersession history; suppressed items; **inferences**; and contentless erasure tombstones. Inferences are the non-obvious inclusion: PER-10 permits an inference to shape output while forbidding it from being asserted about the user, and a user cannot audit what they are never shown. Raw transcripts are excluded — they drown the signal. The export is **groupable by subject**, which costs nothing once every fact carries one and is the whole of the third-party export story — no second artefact.
16. The **Notebook** is computed over facts on read, never materialised, so there is no derived copy for Erase to chase (ADR-0008). It renders **facts only, through templates** — no model-written prose — and only those whose provenance is `asserted` or `confirmed`. Inferred facts and suppressed facts do not render, and no page signals that either exists; the Audit Export remains the only surface that hides nothing. A **Topic Digest** is a Notebook page scoped to one topic, and inherits all of this.
17. Every fact carries a **Statement** — its canonical sentence, written once at extraction. This is the only point at which a model may rephrase the user, and it is bounded: grammar, disfluencies and deixis, with nothing added, characterised or merged. The Audit Export pairs every Statement with its verbatim utterance, which is what makes the rewriting auditable at all.

**Egress and state**

18. All model traffic passes through a single egress chokepoint, the local adapter included (ADR-0002).
19. A readable **Privacy Status** reports disk encryption, whether reachability is genuinely Tailscale-only, where the chokepoint currently points, whether a Diagnostic Session is live, how many captures are still pending on this device, and whether the browser has granted persistent storage for them. This is what turns "prove it" from a conversation into a screen.

## Subjects who are not the user

Every adversary above is someone the user is protected *from*. The people held in Relations — colleagues, family, friends, clinicians — are neither: they are **Subjects** of the memory and not parties to it. They never consented, and they cannot invoke anything in this document.

**This section makes them no promises, and none should be read into it.** The project is in no position to make any: it cannot notify them, authenticate them, or serve them. What requirements 11–14 buy is not a right but a *foundation* — structure adopted now because it cannot be retrofitted, so that the user is able to act decently toward the people in their life and so that a claim becomes possible later.

Two things follow from that, and they are the reason this is not simply deferred.

**The line is provenance, not content.** The tempting rule — that a Relation may hold a name and a tie but not health, opinions or conflicts — is unbuildable and wrong. Unbuildable because enforcing it means a classifier standing between the user and their own memory, wrong in both directions, refusing to record that their mother has an appointment on Thursday. Wrong because under custody the system does not get to censor its owner. The distinction that survives is not *what* is held about someone but *who worked it out*, and that falls out of a field PER-10 already made first-class.

**An inference about someone who is never in the room cannot be calibrated.** PER-10 permits an inference to shape output, forbids it from being asserted, and relies on Calibration to keep it honest — a rule written for a subject who is present to object, where *silence is not confirmation* presumes a chance to speak. A third party never gets that chance, in any session, ever. An inference about them could never move from `inferred` to `confirmed` by the only route the system has, so it would sit in the store shaping the assistant's view of a real person permanently and uncorrectably. That is a difference in kind, not degree, and it is why requirement 12 is a refusal rather than a caveat.

**When this stops being enough.** Under the GDPR's household exemption the user's own note-keeping is exempt, but Recital 18 is explicit that the Regulation still applies to whoever "provides the means" — the provider is never exempt, settled since WP29 Opinion 5/2009. Today there is arguably no provider-side processing at all, which is the cleanest position available and the one this architecture already occupies. It ends the moment anything leaves the machine, which is the *same* trigger as custody and egress: it fires when ADR-0002's chokepoint starts pointing off-machine. The preconditions are listed under [What we do not yet claim](#what-we-do-not-yet-claim).

## Amendments this document makes to PER-9

- *"Memory exposure in v0 is a read-only export"* → a read-only export **and an out-of-band erase**. Erase is memory mutation, and it cannot wait.
- *"Sparring shape: voice in, text out"* → **text in, text out**. Voice never enters the system (ADR-0003).
