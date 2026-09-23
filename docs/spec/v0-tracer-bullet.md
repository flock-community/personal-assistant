# v0 tracer bullet


Angelo's comment and the ticket body describe two different slices. The comment's slice proves plumbing but teaches nothing about the top risk (recall). The body's slice needs that plumbing to exist first. Proposal: build both, in order, and only call the second one the v0 tracer bullet.

### Bullet 0 — walking skeleton (Angelo's slice)

**Slice.** On the dev laptop, the user dictates into a local web frontend using OS dictation; the text goes to the backend, which sends it through the egress chokepoint (ADR-0002) to llama.cpp (ADR-0005) and returns the reply; the frontend shows it.

**Real:** install scripts for backend and frontend, Kotlin backend (ADR-0004), llama.cpp, egress chokepoint, Tailscale reachability, logs with no content.
**Faked:** the client (desktop web page, **throwaway** — does not decide PER-19), no storage, no context assembly beyond the current utterance.

**Acceptance.** A clean laptop reaches a working round trip by running the install scripts only. `grep` over all logs after a session finds no utterance or reply text.

### Bullet 1 — v0 tracer bullet: recall-grounded sparring

**Slice.** The user spars in session A and ends it with an explicit command. A week later, in session B on the same Thread, the assistant's first relevant turn uses what was established in A — rendered as neutral dated records, not "you concluded X" — and the user can see it did.

**Real (foundation):**
- SQLite store: Utterances and Facts. Each Fact has Statement, Subject, Provenance, validity interval (PER-10, PER-17, PER-30).
- Write trigger: Fact extraction from every user Utterance. Assistant replies are not stored.
- Recall: FTS5 only, no vectors (PER-12 stage 1).
- Context assembly as a pure domain function (ADR-0009): pre-injected, current resolved intent restated every turn (PER-27).
- Session boundary: explicit end command. No inferred session end.
- Erase: a frontend control, outside the sparring conversation (PER-11, ADR 0010). The user selects a Fact on the Notebook page and confirms. The assistant never erases in response to an Utterance. The backend endpoint is **foundation**; the bullet 0 web page that calls it is **throwaway**.
- Supersede: an Utterance that contradicts a Fact closes the old Fact's validity.

**Faked / seam only:**
- Consolidation: interface only, no pass (PER-10).
- Notebook: one page, the dated Session log, rendered from Facts through a template.
- Audit Export, Topic Digest, Suppress: out of bullet 1.
- Client: still the bullet 0 web page.

**"Minimally", as numbers.** One recall method (FTS5), one Notebook page, one destructive verb (Erase), one session-end trigger (explicit).

**Acceptance criteria.**
1. Recall: a Fact established in session A appears in the assembled context of session B, 7 or more days later, when B's Utterance is on the same Thread.
2. Staleness: a Fact superseded in session A is not served in session B; only the current Fact is.
3. Faithfulness: for 20 extracted Facts from a realistic rambling NL/EN transcript (PER-14 WER range, not a clean one), a human check finds zero Statements that add a detail not in the Utterance.
4. Erase: after Erase of a Fact from the frontend, it is absent from recall, the Notebook, and the SQLite file (verified by string search on the file).
5. Privacy: no memory content in any log.

### Feedback loop

The builders use bullet 1 for their own sparring for 2 weeks. The question it answers: **does recall entering a session make the sparring noticeably better, or is the model's variance larger than the effect?** Each builder notes, per session, whether the recalled context was used, ignored, or wrong. That decides whether bullet 3 (consolidation) or better retrieval (vectors) comes next.

### Next slices

- **Bullet 2:** native client with on-device STT and an offline capture queue (PER-19, PER-20). Replaces the throwaway web page.
- **Bullet 3:** Consolidation pass and mechanical contradiction surfacing; vectors if FTS5 recall fails acceptance 1 in practice.

Bullet 1 does not box these in as long as the client talks to the backend through a port, and Consolidation has its seam from day one.
