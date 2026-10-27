/* Foundation: the session contract between client and backend (ADR 0009, ADR 0011).
   RFC 3339 with offset. A UserMessage.authoredAt is capture time on the device (ADR 0011), not arrival time; the assistant writes against it. */
type Instant = String

type MessageId = String(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/g)
type SessionId = String
type ClientGroupRef = String

/* The Wirespec TypeScript emitter does not discriminate the Message union (no shared tag; TS narrows only on the presence of answers), so role carries the split per §2's stated fallback. Not the forbidden role-of-the-user field: this discriminates the message type, not the user's assertion. */
enum Role {
  USER,
  ASSISTANT
}

/* messageId is minted by the client (the capture id of ADR 0010) and is the idempotency key; a repeated messageId is acknowledged again and stored once. */
type UserMessage {
  role: Role,
  messageId: MessageId,
  authoredAt: Instant,
  text: String
}

/* An earlier Fact that was in the model input for a reply. validFrom is when the Fact became true. */
type RecalledFact {
  validFrom: Instant,
  statement: String
}

/* One AssistantMessage per session per batch; answers lists the user messages it answers, in order. recalled lists the earlier Facts the reply was given, so the user can see what was used. */
type AssistantMessage {
  role: Role,
  messageId: MessageId,
  authoredAt: Instant,
  text: String,
  answers: MessageId[],
  recalled: RecalledFact[]
}

/* No provenance, no facts, no inference on the wire: every stored utterance is asserted by definition (ADR 0011). */
type Message = UserMessage | AssistantMessage

/* At most one of sessionId / clientGroupRef. Neither: the server mints a new session for the batch. clientGroupRef: every batch with that ref, in any request, maps to one session, minted on first sight with openedAt preceding the earliest authoredAt (ADR 0011). sessionId: must exist, else 400. The server never assigns a batch to an existing session on its own. */
type SendMessages {
  sessionId: SessionId?,
  clientGroupRef: ClientGroupRef?,
  messages: UserMessage[]
}

type SendMessagesReceipt {
  sessionId: SessionId,
  accepted: MessageId[]
}

/* messages is ordered by authoredAt. thread is the name of the Thread the model assigned; absent until the first extraction. title is the name the first extraction gave the Session, never changed after. closedAt is set once the user closes the session (ADR 0011). */
type Session {
  sessionId: SessionId,
  openedAt: Instant,
  closedAt: Instant?,
  thread: String?,
  title: String?,
  messages: Message[]
}

/* A Session as the session list shows it: the fields of Session without its messages. */
type SessionSummary {
  sessionId: SessionId,
  openedAt: Instant,
  closedAt: Instant?,
  thread: String?,
  title: String?
}

/* The Session log page of the Notebook, rendered from Facts by a template (ADR 0008). */
type Notebook {
  markdown: String
}

/* One page of the Audit Export. title is the name other pages link to as [[title]] or [[title#heading]]. path places the page in an Obsidian vault. */
type AuditPage {
  path: String,
  title: String,
  markdown: String
}

/* Every page of the Audit Export, rendered from the store by templates on read. The first page is the index. */
type AuditExport {
  pages: AuditPage[]
}

type Problem {
  code: String,
  description: String?
}

/* The ack is a durable-write acknowledgement (ADR 0010); it does not wait for the reply (ADR 0011). A closed session takes no new messages: 400 with code session-closed. */
endpoint PostMessages POST SendMessages /messages -> {
  200 -> SendMessagesReceipt
  400 -> Problem
}

/* onboarding: the user asks for the Onboarding Session, which starts with the assistant's opening Message. The trigger is the user's action and nothing else (throwaway: a product with more than one user replaces it). */
type OpenSessionRequest {
  onboarding: Boolean
}

/* The user opens a Session (ADR 0011). A Session minted for a batch of captures never carries the opening Message. */
endpoint OpenSession POST OpenSessionRequest /sessions -> {
  200 -> Session
}

/* Every Session with a Message from the user, open and closed, newest first. A Session the user has said nothing in is left out. */
endpoint ListSessions GET /sessions -> {
  200 -> SessionSummary[]
}

endpoint GetSession GET /sessions/{id: SessionId} -> {
  200 -> Session
  404 -> Problem
}

/* The user closes the session. The backend never closes one on its own (ADR 0011). Closing twice keeps the first closedAt. */
endpoint CloseSession POST /sessions/{id: SessionId}/close -> {
  200 -> Session
  404 -> Problem
}

endpoint GetNotebook GET /notebook -> {
  200 -> Notebook
}

endpoint GetAudit GET /audit -> {
  200 -> AuditExport
}

/* The chat models the model server serves, and the one the assistant uses now (ADR 0024). current is absent while
   the model server serves none. The embedding model is never listed. */
type ModelList {
  current: String?,
  available: String[]
}

type ModelChoice {
  name: String
}

/* 503 with code models-unavailable: the model server did not answer. */
endpoint ListModels GET /models -> {
  200 -> ModelList
  503 -> Problem
}

/* Replies, Extraction and Consolidation use the chosen model from the next call on, until the backend restarts
   (ADR 0024). 400 with code model-not-served: the model server serves no model by that name. 409 with code
   model-fixed: the model server serves only the model it started with. 503 with code models-unavailable. */
endpoint SwitchModel PUT ModelChoice /models/current -> {
  200 -> ModelList
  400 -> Problem
  409 -> Problem
  503 -> Problem
}

/* Streaming (docs/spec/streaming.md). SNAPSHOT: the reply so far, sent when a client connects mid-reply. DELTA: the next
   piece of the reply, to append. DONE: the stored reply, whole, which GetSession returns from now on. FAILED: the reply
   failed before it was stored, and what was streamed of it is void. answers names the user messages the reply answers. */
enum ReplyEventKind {
  SNAPSHOT,
  DELTA,
  DONE,
  FAILED
}

/* The meters (tok/s and the context bar). promptTokens is the model input: the server's estimate until the model
   reports its own count at DONE. window is the context window Context Assembly fills. tokensPerSecond counts from the
   first token, so the time before it (a cold model loading) does not count against the speed. */
type ReplyStats {
  promptTokens: Integer,
  completionTokens: Integer,
  window: Integer,
  tokensPerSecond: Number
}

type ReplyEvent {
  kind: ReplyEventKind,
  sessionId: SessionId,
  answers: MessageId[],
  text: String,
  stats: ReplyStats
}

/* Pushed over a WebSocket at /sessions/{id}/stream. Channels carry no path in Wirespec, so the socket is hand-rolled on
   both sides; the message type is this one. The stream is a view: the stored reply stays the one GetSession returns. */
channel ReplyStream -> ReplyEvent
