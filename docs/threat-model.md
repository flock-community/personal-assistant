# Threat model

What "private and trustworthy" formally asserts, and against whom. The governing rule is that v0 is allowed a *smaller* claim but never a *false* one: a property that does not hold yet is not claimed with an asterisk, it sits in [What we do not yet claim](#what-we-do-not-yet-claim) until a mechanism lands.

## The claim

> Your data lives on hardware you control. Nothing leaves it in a form anyone else can read.

That is **custody**, not mere locality — the distinction matters because it is what lets an encrypted backup, or a future delegation to a remote model, exist without breaking the sentence. In v0 the behaviour is stricter than the claim: nothing leaves at all.

"No telemetry" is not a separate promise. It is a consequence of the one above.

## The protected asset

Every artefact the system holds about the user is **Personal Data**, derived artefacts included: utterances, facts, embeddings, assembled prompts, replies, consolidation summaries and logs. There is no lower tier.

An embedding of an intimate fact is the intimate fact, and a debug log of context assembly is the most intimate document in the system. Tiering is where claims like this leak, and the only thing uniformity costs is casual logging — which is forbidden below anyway.

The system holds **no audio**: speech is transcribed by the OS before it reaches the assistant (ADR-0003).

## Adversaries

| Adversary | Disposition | Mechanism |
|---|---|---|
| A cloud provider or model provider reading your data | **Defended** | No model traffic leaves the machine; enforced at a single egress chokepoint (ADR-0002) |
| A thief with your laptop | **Reported, not defended** | FileVault defends this when on; the assistant reports whether it is, and requires nothing |
| A future self who regrets what they said, or recall arriving at the wrong moment | **Defended** | Erase and Suppress; provenance on every fact (PER-10) |
| A network attacker between client and backend | **Inherited** | Tailscale/WireGuard (PER-9 premise) |
| The OS dictation layer | **Disclosed, outside the custody boundary** | See below |
| Someone at your unlocked screen — housemate, borrower | **Explicit non-goal** | — |
| Legal compulsion: subpoena, border search | **Explicit non-goal** | — |
| Malware running with your privileges | **Explicit non-goal** | — |

The three non-goals are stated so nobody assumes otherwise. A single-user assistant that claimed to defend against malware holding root on the same box would be lying, and the other two are out of reach for a laptop-hosted personal tool.

### The custody boundary

The assistant claims custody over everything its own code touches, on the user's own devices. **Transcription is outside that boundary.** Speech is handled by the OS dictation layer, and the assistant cannot observe, control, or make any claim about it.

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

## What we do not yet claim

- **Encryption at rest.** FileVault is reported, not required, and there is no application-level encryption. The day this runs anywhere but the owner's own laptop, custody needs app-held keys; the `MemoryPort` seam (PER-12) is where that swap happens.
- **Anything about a remote model provider.** There is no provider today, so today's claim is the stronger one. Preconditions for a delegation claim: the boundary rule (out of scope per PER-9) and per-delegation disclosure.
- **Custody of transcription.** See the custody boundary above. On iOS with Dutch or English on A12+ hardware this is believed to hold; on Android with Dutch it is believed not to. Neither can be verified from inside the app.
- **Erasure of copies you made.** Audit Exports and backups you have taken are outside the system's reach.
- **Mid-conversation erasure.** Erase takes effect at the next turn's context assembly, not within the turn in flight.
- Defence against the three non-goal adversaries above.

## v0 requirements

**Logging and diagnosis**

1. No log line contains an utterance or memory content. Observability is built on identifiers, counts and timings from the first commit.
2. A **Diagnostic Session** is the only route to content-bearing traces: user-initiated, time-boxed, visible while active, auto-expiring. Its traces are Personal Data and are subject to Erase. Redacting log sinks are rejected — redaction of free-form personal speech fails precisely on the unusual content that matters.

**Capture**

3. The client holds a text-only **Capture Buffer**, bounded, retained only until the backend acknowledges a durable write. It is a waypoint, not a second copy.
4. The buffer is explicitly excluded from iCloud and system backup. Default inclusion would be a plain custody violation.
5. Android input fields set `IME_FLAG_NO_PERSONALIZED_LEARNING`. It is advisory and does not stop server-side transcription, but it is the correct signal to send and costs one attribute. No iOS equivalent exists, and detecting dictation via a custom `UITextInput` conformer is deliberately not done — it would be fragile code yielding a flag that still cannot reveal the recognition path.

**Memory**

6. Two distinct verbs. **Supersede** closes a fact's validity interval and keeps the history — that history is the product. **Erase** destroys (ADR-0001).
7. Erase reaches the fact row, its full-text index entry, its embedding and its source utterance, synchronously. Consolidation artefacts derived from an erased fact are **erased and re-derived, never patched** — an LLM-written summary cannot be surgically edited.
8. **Suppress** is a state consulted at context assembly: retained, exportable, never re-entering a conversation. Without it, the only protection against untimely recall is destruction, which would make the system punish the user for having been honest with it.
9. Erase and Suppress are invoked **out of band** — a maintenance command, not the sparring conversation. This keeps PER-9's "no conversational memory mutation in v0" intact, and suits an act that should feel weighty.

**Exposure**

10. The **Audit Export** contains live facts with provenance, validity interval and source thread; supersession history; suppressed items; **inferences**; and contentless erasure tombstones. Inferences are the non-obvious inclusion: PER-10 permits an inference to shape output while forbidding it from being asserted about the user, and a user cannot audit what they are never shown. Raw transcripts are excluded — they drown the signal.
11. The **Topic Digest** is a separate artefact with the opposite design goal, selection rather than completeness. It discharges no claim, and as an LLM-written consolidation artefact it inherits requirement 7.

**Egress and state**

12. All model traffic passes through a single egress chokepoint, the local adapter included (ADR-0002).
13. A readable **Privacy Status** reports disk encryption, whether reachability is genuinely Tailscale-only, where the chokepoint currently points, and whether a Diagnostic Session is live. This is what turns "prove it" from a conversation into a screen.

## Open: people who are not the user

Every adversary above is someone the user is protected *from*. Relations hold facts about colleagues, family and clinicians who never consented and cannot erase, export or suppress anything — a third party is a *subject* of the memory, not a party to it. PER-10 routed this here and it is not yet answered: whether third parties are a subject class with their own rules, what a Relation may hold about one, and whether Erase and the Audit Export extend to them.

Nothing in this document should be read as a claim about them.

## Amendments this document makes to PER-9

- *"Memory exposure in v0 is a read-only export"* → a read-only export **and an out-of-band erase**. Erase is memory mutation, and it cannot wait.
- *"Sparring shape: voice in, text out"* → **text in, text out**. Voice never enters the system (ADR-0003).
