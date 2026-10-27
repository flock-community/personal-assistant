# v0 tracer bullet

This spec defines the first two builds of the assistant, and what comes after them.

- **Slice 0** connects all parts of the system. It stores nothing.
- **Slice 1** is the v0 tracer bullet. The assistant uses what the user said in an earlier Session.
- **Slice 1b** adds Onboarding, so that Recall starts with a seed.

Each part of a slice is labelled:

- **Foundation**: we keep it in the product.
- **Throwaway**: we replace it in a later slice.

## Slice 0: end-to-end connection

### What the user does

The user runs the install scripts on the dev laptop. The user opens the client in a desktop browser and speaks with the dictation of the operating system. The client sends the text to the backend. The backend sends the text to the local model and returns the reply. The client shows the reply.

### What is in the slice

- **Install scripts** for the backend, the model and the client. Foundation.
- **Backend** in Rust (ADR 0027; first built in Kotlin, ADR 0004). Foundation.
- **Model** on one of two engines (ADR 0005). Foundation.
  - An Apple Silicon Mac runs MLX models on oMLX with the `grammar` extra.
  - A Linux desktop with an NVIDIA GPU runs GGUF models on llama.cpp with CUDA.
- **Egress point**: all model traffic goes through one component (ADR 0002). Foundation.
- **Network**: the client reaches the backend over Tailscale. Foundation.
- **Client**: the v0 Progressive Web App (ADR 0009), in a desktop browser only. Throwaway: we expect to replace it after v0.

### What is not in the slice

- The backend stores nothing.
- The model gets only the current text. It gets no earlier turns.

### Acceptance

1. On a clean laptop, the install scripts alone give a working round trip.
2. After a Session, a search of all logs finds no text that the user said and no reply text.

## Slice 1: the assistant uses an earlier Session

### What the user does

The user talks with the assistant in Session A on a Thread (a strand of the user's life, for example a house move). The user closes Session A. A week later, the user starts Session B on the same Thread. The assistant uses what the user said in Session A. The user can see which earlier Facts the assistant used.

### What is in the slice

All parts below are foundation, except where stated.

- **Store**: one SQLite file. It holds each Utterance and each Fact. A Fact has a Statement, a Subject, a Provenance and the time interval in which it is true.
- **Write**: the backend stores each Message of the Session, replies of the assistant included. It extracts Facts only from the Messages of the user.
- **Search**: SQLite full-text search (FTS5). No vector search.
- **Context**: before each turn, the backend selects Facts and adds them to the model input (ADR 0012). It shows each Fact as a dated record, for example "2026-09-16: the move is planned for March". It does not write "you concluded X". Each turn, it restates what the user wants now.
- **Session end**: the user closes a Session in the client (ADR 0011). After 30 minutes without a Message from the user, the backend computes the close-time Facts of the Session, but the Session stays open (ADR 0012).
- **Supersede**: when a new Message contradicts a Fact, the backend closes the time interval of the old Fact. The old Fact stays in history.
- **Notebook**: one page, a dated log of Sessions. A template makes it from Facts. No model writes it.

### What is not in the slice

- **Consolidation**: no background pass over past Sessions. The backend has the interface for it, with no implementation.
- **Exports**: no Audit Export and no Topic Digest.
- **Erase and Suppress**: not available. Slice 1 makes no claim that the user can destroy data.
- **Privacy Status**: not available. Slice 1 makes privacy claims 1 and 2 of the threat model only.
- **Client**: the desktop browser from slice 0 stays. No capture on the phone.

### Limits

- One search method: full-text search.
- One Notebook page: the Session log. (ADR 0025 replaced it with the wiki the model writes.)
- One way to end a Session: the user closes it.

### Acceptance

1. **Recall**: a Fact from Session A is in the model input of Session B, 7 or more days later, when Session B is on the same Thread.
2. **Old Facts**: when Session A superseded a Fact, Session B gets only the new Fact.
3. **Correct Statements**: take 20 Facts extracted from a real, unedited recording of mixed Dutch and English speech. A person checks each Statement against its Message. No Statement adds a detail that the Message does not contain.
4. **Logs**: no log contains text from the store.

## Slice 1b: Onboarding

### What the user does

The user opens the client for the first time. The assistant says what it is and what it cannot do yet, and invites the user to talk about themselves. The assistant shows the Statements it extracted, and the user corrects misheard words. `onboarding.md` defines the flow and the texts.

### What is in the slice

All parts below are foundation, except where stated.

- **System Framing**: the standing instructions in every prompt (part 1 of Context Assembly).
- **Onboarding**: a fixed opening Message, and Onboarding instructions added to the System Framing in the first Session.
- **Read-back**: the assistant lists the Statements it extracted.
- **Correct**: the user can correct a Statement that misrepresents their Message (ADR 0014).
- **Relation link**: the user can say that two names are one person (ADR 0007).
- **Trigger**: the first Session the user opens. Throwaway.

### Acceptance

The acceptance items in `onboarding.md`.

### Feedback

The builders go through Onboarding, then use slices 1 and 1b for their own Sessions for 2 weeks. After each Session, each builder writes down if the earlier Facts were used, ignored, or wrong.

The feedback answers one question: do earlier Facts make the Sessions better, or does the model vary more than the change that the Facts cause? The answer decides which of the next slices comes first: Consolidation or vector search.

## Next slices

- **Slice 2**: capture on the phone. The client keeps what the user says while the laptop is off, and sends it when the backend is reachable (ADR 0010). The backend replies when it receives it (ADR 0011).
- **Slice 3**: Consolidation, and a check that shows the user when a new Message contradicts a stored Fact. Vector search, if full-text search fails acceptance item 1 in use.
- **Erase**: the user can destroy a Fact and all data made from it (ADR 0001). The user asks in a Session or selects Facts on the Notebook, and confirms in the client (ADR 0013).

Slice 1 does not block these slices if the client talks to the backend through one interface, and the Consolidation interface exists from the start.

## Sources

Linear: PER-9 (map), PER-10, PER-11, PER-12, PER-14, PER-17, PER-19, PER-20, PER-22, PER-27, PER-30.
