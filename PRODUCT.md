# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Delegated. No frontend scaffold exists yet; the choice was left to me.

Recommended: **Vite + TypeScript + React**, plain CSS (custom properties, no utility framework), `vite-plugin-pwa` for the manifest and service worker, and a thin IndexedDB wrapper for the capture buffer. Reasoning:

- ADR-0009 fixes the client as one PWA serving Safari, Chrome and desktop, and labels the UI, framework, styling and app shell **replaceable**. That argues for an ordinary, widely-known stack over anything the next client would have to unpick.
- The Wirespec contract in `server/src/main/wirespec/` emits TypeScript, so a TS client consumes the HTTP contract — the part ADR-0009 labels foundation — without a hand-written mapping layer.
- ADR-0010 needs IndexedDB, `navigator.storage.persist()`/`persisted()`, a `visibilitychange` flush and a service worker for installability. All are plain web platform; the framework only has to stay out of the way.
- Compose Multiplatform Web was rejected in ADR-0009's own reasoning (Beta, canvas-drawn), and Kotlin Multiplatform was rejected as the client.

Open: nothing in this stack is load-bearing for a claim. Replacing React with Svelte or with no framework at all would not change any decision recorded here.

## Users

One person: the owner of the hardware the assistant runs on. In v0 that is the builder, using it daily as the first real user.

Two situations, both real:

- **Away from the desk** — on a walk, on a phone, mid-thought. Captures an utterance in seconds and moves on. The backend laptop is usually asleep, so the capture waits (ADR-0010, ADR-0011).
- **At the desk** — spars: questions, pushback, holding a thread while the user thinks something through. The session opens already grounded in where the last one left off.

"Built for someone else, eventually" — a second user is an explicit future, not a v0 audience.

## Product Purpose

A private assistant you can spar with, that remembers what you concluded and that you can trust with the things worth sparring about.

Its value is the user reaching a better conclusion, not the assistant supplying one. Success is the user telling it the things that let it know them — which only happens because the data stays theirs.

## Positioning

Two load-bearing properties, and everything else bends around them:

- **Sovereign.** The user's data exists in readable form only under their own custody. The model runs on their hardware. This is a claim the system is held to, not a posture: `docs/threat-model.md` records what is claimed today and, deliberately, what is *not yet claimed*. A property that does not hold yet sits in "what we do not yet claim" until a mechanism lands.
- **At-hand.** Thought to captured, in seconds, from wherever the user is.

Sovereignty is what licenses the depth of input that makes the assistant worth having.

What a neighbouring product could not truthfully copy: one store with one delete path, where Erase reaches the fact, its index entry, its embedding, its source Message and every summary derived from it (ADR-0001); and a read surface that is a projection over that same store rather than a second copy of it (ADR-0008).

## Operating Context

- **Backend:** Kotlin on the JVM, hexagonal, on the user's own laptop. The laptop sleeps, so the backend is unreachable for long periods. Hardware that stays awake is a recommendation to the user, not a requirement.
- **Network:** Tailscale/WireGuard between client and backend. Distribution of the client is a URL — no store review, no code signing.
- **Inference:** llama.cpp, or MLX on Apple Silicon, behind a single outbound port (ADR-0002, ADR-0005).
- **Store:** SQLite with sqlite-vec; embeddings live in the same file as their facts (ADR-0006).
- **Dictation:** handled by the OS before text reaches the assistant, and explicitly outside the custody boundary (ADR-0003). iOS is the stronger platform for this; Android, and Dutch on Android in particular, is the weak case.
- **Languages:** the user mixes Dutch and English. A Statement follows the language of its source Message and never translates a Term.
- **Method:** wayfinding — one question at a time on a Linear map, hard-to-reverse decisions become ADRs. Tracer bullets: the thinnest slice piercing capture → memory → conversation, before any layer is built well. Every v0 shortcut is labelled at the time as throwaway or foundation.

## Capabilities and Constraints

Vocabulary is fixed in `CONTEXT.md` and is opinionated on purpose — the terms below are the ones to use, and drifting to a synonym usually means drifting to a different concept. Non-negotiable in any surface copy: **Recall** and **Notebook**, never "memory"; **Utterance**, never "message"; **Session**, **Thread**, **Fact**, **Statement**, **Relation**, **Provenance**, **Supersede**, **Erase**, **Suppress**. This is a surface-copy rule. **Message** is the glossary's name for one turn on the wire, in code and in the server; it does not appear in copy the user reads.

Confirmed for the client:

- One PWA serves iOS, Android and the desktop browser (ADR-0009). Safari and Chrome supported. Installing to the home screen is optional and never required.
- No Siri, Shortcuts, Action Button, widget or share-sheet entry point. **The user opens the app to capture.** This is the accepted cost of ADR-0009 and the thing v0 is testing.
- The client always accepts input, online or not. Each utterance is written to IndexedDB before anything is sent; the queue drains while the app is open plus one best-effort flush on hide. Queued entries render as **pending**.
- Delivery is at-least-once, keyed on a client-minted `messageId`. Contract fields: `messageId`, `authoredAt`, optional `clientGroupRef`. A first batch carries no `sessionId`; the server mints one. The server maps one `clientGroupRef` to one `sessionId` and returns it.
- The app calls `persist()` on the first capture and reads `persisted()`. Where the result is false, **the app says so** and keeps accepting captures.
- **Several sessions can be open at once.** The user opens and closes a session; nothing times out. The client has a list of sessions.
- A capture arriving without a session joins a session the server mints for it. The server never picks an existing session for a capture.
- One reply per batch per session per drain: five captures from one walk are stored as five Messages and shown as five utterances, in order, unchanged, with one reply.
- The assistant writes the reply against `authoredAt`, not arrival time — a dated record.
- **Privacy Status** is a runtime surface: whether FileVault is on, the number of pending captures, whether storage is persisted. It reports state rather than asserting prose.
- Web Push carries "the assistant has replied". Nothing depends on it — it needs an installed web app on iOS and is absent in a plain browser tab.
- The Notebook renders Facts only, through templates — never model-written prose. Only `asserted` and `confirmed` Facts render; `inferred` ones appear solely in the Audit Export.
- The client receives text only. No microphone access, no audio anywhere in the system.

Undecided, and not to be invented:

- What the backend does with a capture beyond replying to it; whether fact extraction runs over a capture the user never spars over.
- The rule governing what may cross the boundary as a **Delegated Capability**.
- Whether Background Sync gets added as a second drain path on Android.
- Whether a later native capture shim lands.

## Brand Commitments

- Name: **Personal Assistant** (working name; Linear team of the same name).
- Voice: direct, literal, unornamented. The repo's own docs are written this way on purpose — no metaphor for mechanism, no analogies, no "it's not X, it's Y", no lead-ins, no editorialising. Product copy follows the same rule.
- The assistant is **Attuned**, never **Presumptuous**: an inference may shape a reply while exposing the evidence it rests on, so the user can argue with the reasoning. It may not be stated as a fact about the user, and it may not leave the conversation.
- **Calibration** is how an inference gets exposed. Passive annotates inline and requests nothing; active asks outright and is reserved for irreversible acts. Silence is never confirmation.
- Claims discipline: the UI states only what the system can be held to today. A property that does not hold yet is not shown with an asterisk — it is absent.
- The Notebook gives no sign that a suppressed memory exists. No counter, no placeholder, no metadata hint.

## Evidence on Hand

- `CONTEXT.md` — the glossary. The authority on every product term.
- `docs/threat-model.md` — the claim, the protected asset, the adversary table with dispositions, and what is not yet claimed.
- `docs/adr/0001`–`0008` on `main`; `0009` (v0 client is a PWA), `0010` (capture buffer drains in the foreground) and `0011` (captures are answered when the backend wakes) on branch `juliusvandis/per-20-capture-when-the-backend-is-asleep`.
- Linear team `Personal Assistant` — the live wayfinding map.
- `server/` — Kotlin hexagonal scaffold, directories only, no code yet.

Absent, and not to be fabricated: no users besides the builder, no testimonials, no benchmarks, no pricing, no deployment or availability claims, no logo or visual identity, no screenshots of a prior interface.

## Product Principles

1. **The claim governs the copy.** A surface may state only what the threat model claims today. Not yet claimed means not shown.
2. **Sparring, not answering.** The interface is built for the user reaching their own conclusion — pushback, held threads, visible reasoning — not for a fast reply.
3. **Capture must never be refused.** Input is accepted whatever the state of the network or the backend, and the user is told plainly where their capture stands.
4. **One store, one delete path.** No surface may hold or cache anything Recall cannot represent, because everything the user erases has to be reachable from one place.
5. **Expose the inference.** Anything the assistant worked out rather than was told is shown as such, with its evidence, so the user can correct it.
6. **Label the throwaway.** The v0 client is replaceable by decision; the HTTP contract, the capture contract and the phone's place inside the custody boundary are foundation.

## Accessibility & Inclusion

- Mixed Dutch/English content in the same session, and often in the same utterance. Text rendering, `lang` handling and any typography choice must carry both without either looking like the exception.
- Used one-handed on a phone, outdoors, mid-walk, sometimes in bright sun — and at a desk for long reading sessions. Both are primary, neither is the mobile-adapted version of the other.
- No standard has been named. WCAG 2.2 AA is the assumed floor until the user says otherwise.
