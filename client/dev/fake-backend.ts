import { readFileSync } from "node:fs";
import type { IncomingMessage, ServerResponse } from "node:http";
import type { Plugin } from "vite";
import type {
  AssistantMessage,
  AuditPage,
  Message,
  ModelChoice,
  ModelList,
  OpenSessionRequest,
  Problem,
  Session,
  SessionSummary,
  SendMessages,
  SendMessagesReceipt,
  UserMessage,
} from "../src/generated/model/index.ts";

/**
 * Throwaway. Stands in for the Kotlin backend when FAKE_BACKEND=1. e2e/
 * uses it to put the backend to sleep, which the real backend cannot do.
 */

export const REPLY_DELAY_MS = 1500;

interface StoredSession {
  sessionId: string;
  openedAt: string;
  closedAt?: string;
  messages: Message[];
}

export interface Store {
  sessions: Map<string, StoredSession>;
  sessionIdByGroupRef: Map<string, string>;
  storedMessageIds: Set<string>;
  nextSessionSeq: number;
  /** Adjustable over POST /__dev/backend/reply-delay/<ms>, so the reply choreography can be watched at length. */
  replyDelayMs: number;
  models: ModelList;
}

export function createStore(): Store {
  return {
    sessions: new Map(),
    sessionIdByGroupRef: new Map(),
    storedMessageIds: new Set(),
    nextSessionSeq: 1,
    replyDelayMs: REPLY_DELAY_MS,
    models: { current: "Qwen3.8-27B-4bit", available: ["Qwen3.8-27B-4bit", "gemma-4-26b-a4b-it-4bit"] },
  };
}

type PostMessagesResult =
  | { status: 200; body: SendMessagesReceipt }
  | { status: 400; body: Problem };

type SwitchModelResult = { status: 200; body: ModelList } | { status: 400; body: Problem };

type GetSessionResult = { status: 200; body: Session } | { status: 404; body: Problem };

function problem(code: string): Problem {
  return { code, description: undefined };
}

// Epoch comparison, not string comparison: the client controls the exact
// formatting of authoredAt (fractional-second precision, offset form), and
// two RFC 3339 instants that differ only in that formatting do not compare
// correctly as strings.
function byAuthoredAt(a: Message, b: Message): number {
  return new Date(a.authoredAt).getTime() - new Date(b.authoredAt).getTime();
}

function earliestAuthoredAt(messages: UserMessage[]): string {
  return messages
    .map((m) => m.authoredAt)
    .reduce((earliest, at) => (new Date(at).getTime() < new Date(earliest).getTime() ? at : earliest));
}

function beforeBatch(messages: UserMessage[]): string {
  return new Date(new Date(earliestAuthoredAt(messages)).getTime() - 1000).toISOString();
}

// The fake backend extracts no Facts and has no Threads, so its Audit Export is the index and one page per Session.
export function auditPages(store: Store): AuditPage[] {
  const sessions = [...store.sessions.values()];
  const title = (session: StoredSession) => `Session ${session.openedAt.slice(0, 10)} ${session.sessionId}`;
  const index = [
    "# Index",
    `## Sessions (${sessions.length})`,
    sessions.map((session) => `- [[${title(session)}]] · No thread · Messages: ${session.messages.length}`).join("\n"),
  ];
  return [
    { path: "Index.md", title: "Index", markdown: index.join("\n\n") },
    ...sessions.map((session) => ({
      path: `Sessions/${title(session)}.md`,
      title: title(session),
      markdown: [
        `# ${title(session)}`,
        ...session.messages.map(
          (message) => `## ${message.role === "USER" ? "User" : "Assistant"} · ${message.messageId.slice(0, 8)}\n\n> ${message.text}`,
        ),
      ].join("\n\n"),
    })),
  ];
}

function mintSession(store: Store, openedAt: string): StoredSession {
  const session: StoredSession = { sessionId: `s-${store.nextSessionSeq++}`, openedAt, messages: [] };
  store.sessions.set(session.sessionId, session);
  return session;
}

function resolveSession(store: Store, body: SendMessages): StoredSession | undefined {
  if (body.sessionId !== undefined) {
    return store.sessions.get(body.sessionId);
  }
  if (body.clientGroupRef !== undefined) {
    const existingId = store.sessionIdByGroupRef.get(body.clientGroupRef);
    const existing = existingId !== undefined ? store.sessions.get(existingId) : undefined;
    if (existing) return existing;
    const session = mintSession(store, beforeBatch(body.messages));
    store.sessionIdByGroupRef.set(body.clientGroupRef, session.sessionId);
    return session;
  }
  return mintSession(store, beforeBatch(body.messages));
}

/**
 * Stores each new message once and acknowledges every message in the batch,
 * repeats included: messageId is the idempotency key (ADR 0010). Schedules a
 * reply to the newly stored messages only, so a retry gets no second reply.
 */
export function postMessages(store: Store, body: SendMessages): PostMessagesResult {
  if (body.sessionId !== undefined && body.clientGroupRef !== undefined) {
    return { status: 400, body: problem("conflicting-session-reference") };
  }
  const session = resolveSession(store, body);
  if (!session) {
    return { status: 400, body: problem("unknown-session") };
  }
  if (session.closedAt) {
    return { status: 400, body: problem("session-closed") };
  }

  const newlyStored: string[] = [];
  for (const message of body.messages) {
    if (store.storedMessageIds.has(message.messageId)) continue;
    store.storedMessageIds.add(message.messageId);
    newlyStored.push(message.messageId);
    const stored: UserMessage = {
      role: "USER",
      messageId: message.messageId,
      authoredAt: message.authoredAt,
      text: message.text,
    };
    session.messages.push(stored);
  }
  session.messages.sort(byAuthoredAt);

  if (newlyStored.length > 0) scheduleReply(store, session.sessionId, newlyStored);

  const accepted = body.messages.map((m) => m.messageId);
  return { status: 200, body: { sessionId: session.sessionId, accepted } };
}

// The fake backend runs no Extraction, so the first five words of the first message stand in for the title it writes.
function title(session: StoredSession): string | undefined {
  const first = session.messages.find((message) => message.role === "USER");
  return first?.text.split(/\s+/).slice(0, 5).join(" ");
}

function summary(session: StoredSession): SessionSummary {
  return { sessionId: session.sessionId, openedAt: session.openedAt, closedAt: session.closedAt, thread: undefined, title: title(session) };
}

export function getSession(store: Store, sessionId: string): GetSessionResult {
  const session = store.sessions.get(sessionId);
  if (!session) {
    return { status: 404, body: problem("unknown-session") };
  }
  return { status: 200, body: { ...summary(session), messages: session.messages } };
}

/** Every Session with a message from the user, newest first. */
export function listSessions(store: Store): SessionSummary[] {
  return [...store.sessions.values()]
    .filter((session) => session.messages.some((message) => message.role === "USER"))
    .sort((a, b) => new Date(b.openedAt).getTime() - new Date(a.openedAt).getTime())
    .map(summary);
}

// The same resource the Kotlin backend serves, so the fake and the real opening read alike.
const OPENING_MESSAGE = readFileSync(
  new URL("../../server/src/main/resources/framing/opening-message.md", import.meta.url),
  "utf8",
).trimEnd();

/** The user opens a Session. An Onboarding Session starts with the opening message. */
export function openSession(store: Store, onboarding: boolean): Session {
  const session = mintSession(store, new Date().toISOString());
  if (onboarding) {
    session.messages.push({
      role: "ASSISTANT",
      messageId: crypto.randomUUID(),
      authoredAt: session.openedAt,
      text: OPENING_MESSAGE,
      answers: [],
      recalled: [],
    });
  }
  return { ...summary(session), messages: session.messages };
}

export function closeSession(store: Store, sessionId: string): GetSessionResult {
  const session = store.sessions.get(sessionId);
  if (session) session.closedAt ??= new Date().toISOString();
  return getSession(store, sessionId);
}

/** The fake serves a fixed pair of models, as oMLX serves every model on disk (ADR 0023). */
export function switchModel(store: Store, body: ModelChoice): SwitchModelResult {
  if (!store.models.available.includes(body.name)) return { status: 400, body: problem("model-not-served") };
  store.models = { ...store.models, current: body.name };
  return { status: 200, body: store.models };
}

/** One AssistantMessage per session per batch, answering every message just accepted. */
function scheduleReply(store: Store, sessionId: string, answers: string[]): void {
  setTimeout(() => {
    const session = store.sessions.get(sessionId);
    if (!session) return;
    const reply: AssistantMessage = {
      role: "ASSISTANT",
      messageId: crypto.randomUUID(),
      authoredAt: new Date().toISOString(),
      text: "Stored.",
      answers,
      recalled: [],
    };
    session.messages.push(reply);
    session.messages.sort(byAuthoredAt);
    log({ event: "reply", sessionId, answers: answers.length });
  }, store.replyDelayMs);
}

function log(fields: Record<string, unknown>): void {
  // Threat model requirement 1: method, path, messageId(s), counts and
  // timings. Never text, not once, not behind a flag.
  console.log(JSON.stringify({ at: new Date().toISOString(), ...fields }));
}

function readBody(req: IncomingMessage): Promise<string> {
  return new Promise((resolve, reject) => {
    const chunks: Buffer[] = [];
    req.on("data", (chunk: Buffer) => chunks.push(chunk));
    req.on("end", () => resolve(Buffer.concat(chunks).toString("utf8")));
    req.on("error", reject);
  });
}

function sendJson(res: ServerResponse, status: number, body: unknown): void {
  res.statusCode = status;
  res.setHeader("content-type", "application/json");
  res.end(JSON.stringify(body));
}

export function fakeBackend(): Plugin {
  const store = createStore();
  let asleep = false;

  async function handlePostMessages(req: IncomingMessage, res: ServerResponse): Promise<void> {
    const start = Date.now();
    const body = JSON.parse(await readBody(req)) as SendMessages;
    const messageIds = body.messages.map((m) => m.messageId);

    const result = postMessages(store, body);
    sendJson(res, result.status, result.body);
    log({
      method: "POST",
      path: "/messages",
      status: result.status,
      messageIds,
      durationMs: Date.now() - start,
    });
  }

  async function handleOpenSession(req: IncomingMessage, res: ServerResponse): Promise<void> {
    const start = Date.now();
    const body = JSON.parse(await readBody(req)) as OpenSessionRequest;
    const session = openSession(store, body.onboarding);
    sendJson(res, 200, session);
    log({ method: "POST", path: "/sessions", status: 200, count: session.messages.length, durationMs: Date.now() - start });
  }

  async function handleSwitchModel(req: IncomingMessage, res: ServerResponse): Promise<void> {
    const result = switchModel(store, JSON.parse(await readBody(req)) as ModelChoice);
    sendJson(res, result.status, result.body);
    log({ method: "PUT", path: "/models/current", status: result.status });
  }

  function handleGetSession(res: ServerResponse, sessionId: string): void {
    const start = Date.now();
    const result = getSession(store, sessionId);
    sendJson(res, result.status, result.body);
    log({
      method: "GET",
      path: `/sessions/${sessionId}`,
      status: result.status,
      count: result.status === 200 ? result.body.messages.length : 0,
      durationMs: Date.now() - start,
    });
  }

  return {
    name: "fake-backend",
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        const url = req.url ?? "";
        const method = req.method ?? "GET";

        if (method === "POST" && url === "/__dev/backend/asleep") {
          asleep = true;
          log({ method, path: url });
          sendJson(res, 200, { asleep });
          return;
        }
        if (method === "POST" && url === "/__dev/backend/reachable") {
          asleep = false;
          log({ method, path: url });
          sendJson(res, 200, { asleep });
          return;
        }
        const delayMatch = /^\/__dev\/backend\/reply-delay\/(\d+)$/.exec(url);
        if (method === "POST" && delayMatch?.[1] !== undefined) {
          store.replyDelayMs = Number(delayMatch[1]);
          log({ method, path: url, replyDelayMs: store.replyDelayMs });
          sendJson(res, 200, { replyDelayMs: store.replyDelayMs });
          return;
        }

        const sessionMatch = /^\/sessions\/([^/]+)(\/close)?$/.exec(url);
        const isMessagesRoute = url === "/messages";
        const isNotebookRoute = url === "/notebook";
        const isAuditRoute = url === "/audit";
        const isSessionsRoute = url === "/sessions";
        const isModelsRoute = url === "/models" || url === "/models/current";
        if (!isMessagesRoute && !isSessionsRoute && !sessionMatch && !isNotebookRoute && !isAuditRoute && !isModelsRoute) {
          next();
          return;
        }

        if (asleep) {
          // A sleeping laptop over Tailscale produces a dead socket, not a
          // 503. Destroying the socket with no response reproduces that,
          // rather than a failure the client was never built to expect.
          req.socket.destroy();
          return;
        }

        if (method === "POST" && isMessagesRoute) {
          void handlePostMessages(req, res);
          return;
        }
        if (method === "POST" && isSessionsRoute) {
          void handleOpenSession(req, res);
          return;
        }
        if (method === "GET" && isSessionsRoute) {
          const listed = listSessions(store);
          sendJson(res, 200, listed);
          log({ method, path: url, status: 200, count: listed.length });
          return;
        }
        if (method === "GET" && isNotebookRoute) {
          // The fake backend extracts no Facts, so its Notebook lists Sessions only.
          const lines = [...store.sessions.values()].map((session) => `## ${session.openedAt.slice(0, 10)} · No thread`);
          sendJson(res, 200, { markdown: ["# Session log", ...lines].join("\n\n") });
          log({ method, path: url, status: 200 });
          return;
        }
        if (method === "GET" && isAuditRoute) {
          sendJson(res, 200, { pages: auditPages(store) });
          log({ method, path: url, status: 200 });
          return;
        }
        if (method === "GET" && url === "/models") {
          sendJson(res, 200, store.models);
          log({ method, path: url, status: 200, count: store.models.available.length });
          return;
        }
        if (method === "PUT" && url === "/models/current") {
          void handleSwitchModel(req, res);
          return;
        }
        const sessionId = sessionMatch?.[1];
        if (method === "POST" && sessionId !== undefined && sessionMatch?.[2]) {
          const result = closeSession(store, decodeURIComponent(sessionId));
          sendJson(res, result.status, result.body);
          log({ method, path: url, status: result.status });
          return;
        }
        if (method === "GET" && sessionId !== undefined) {
          handleGetSession(res, decodeURIComponent(sessionId));
          return;
        }
        next();
      });
    },
  };
}
