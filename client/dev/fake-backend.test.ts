import { describe, expect, it, vi } from "vitest";
import { REPLY_DELAY_MS, answerApproval, closeSession, createStore, getSession, listSessions, openSession, pendingApprovals, postMessages, switchModel, turnSteps } from "./fake-backend";

/**
 * The seed of the real server's test suite: the
 * same messageId posted twice stores once and returns the same sessionId.
 */
describe("postMessages idempotency", () => {
  it("stores a repeated messageId once and returns the same sessionId", () => {
    const store = createStore();
    const message = { role: "USER" as const, messageId: "m1", authoredAt: "2026-09-23T10:00:00Z", text: "hi", braindump: undefined };

    const first = postMessages(store, { sessionId: undefined, clientGroupRef: undefined, messages: [message] });
    expect(first.status).toBe(200);
    const sessionId = first.status === 200 ? first.body.sessionId : undefined;

    const second = postMessages(store, { sessionId, clientGroupRef: undefined, messages: [message] });

    expect(second.status).toBe(200);
    expect(second.status === 200 && second.body.sessionId).toBe(sessionId);
    expect(second.status === 200 && second.body.accepted).toEqual(["m1"]);

    const session = store.sessions.get(sessionId!);
    expect(session?.messages).toHaveLength(1);
  });
});

describe("opening a session", () => {
  it("starts an Onboarding session with the opening message, every time it is asked", () => {
    const store = createStore();

    const first = openSession(store, true);
    expect(first.messages).toHaveLength(1);
    const opening = first.messages[0]!;
    expect(opening.text).toMatch(/^Hi, I'm Milo\./);
    expect(opening.role === "ASSISTANT" ? opening : undefined).toMatchObject({ answers: [] });
    expect(getSession(store, first.sessionId).status).toBe(200);

    expect(openSession(store, true).messages).toHaveLength(1);
  });

  it("opens an ordinary session empty", () => {
    const store = createStore();

    expect(openSession(store, false).messages).toHaveLength(0);
  });
});

describe("replies", () => {
  it("answers a message once, even when a lost ack makes the client post it again", () => {
    vi.useFakeTimers();
    try {
      const store = createStore();
      const message = { role: "USER" as const, messageId: "m1", authoredAt: "2026-09-23T10:00:00Z", text: "hi", braindump: undefined };

      const first = postMessages(store, { sessionId: undefined, clientGroupRef: "g", messages: [message] });
      postMessages(store, { sessionId: undefined, clientGroupRef: "g", messages: [message] });
      vi.advanceTimersByTime(REPLY_DELAY_MS);

      const sessionId = first.status === 200 ? first.body.sessionId : "";
      const session = getSession(store, sessionId);
      const replies = session.status === 200 ? session.body.messages.filter((m) => m.role === "ASSISTANT") : [];
      expect(replies).toHaveLength(1);
    } finally {
      vi.useRealTimers();
    }
  });
});

/**
 * Both messages it answers use a client-chosen authoredAt format without
 * milliseconds; the reply's authoredAt carries them. A naive string
 * comparison between the two formats does not order correctly at every
 * boundary — this pins the epoch comparison instead (ADR 0011: the reply is
 * a dated record against authoredAt, not arrival time; §2: messages is
 * ordered by authoredAt).
 */
describe("authoredAt ordering", () => {
  it("dates an assistant reply after every message it answers, and lists a session in ascending authoredAt order", () => {
    vi.useFakeTimers();
    try {
      const store = createStore();
      const messages = [
        { role: "USER" as const, messageId: "m1", authoredAt: "2026-09-23T10:00:00Z", text: "a", braindump: undefined },
        { role: "USER" as const, messageId: "m2", authoredAt: "2026-09-23T10:00:01Z", text: "b", braindump: undefined },
      ];

      const posted = postMessages(store, { sessionId: undefined, clientGroupRef: undefined, messages });
      expect(posted.status).toBe(200);
      const sessionId = posted.status === 200 ? posted.body.sessionId : "";

      vi.advanceTimersByTime(REPLY_DELAY_MS);

      const result = getSession(store, sessionId);
      expect(result.status).toBe(200);
      const session = result.status === 200 ? result.body : undefined;

      const epochs = session!.messages.map((m) => new Date(m.authoredAt).getTime());
      expect(epochs).toEqual([...epochs].sort((a, b) => a - b));

      const reply = session!.messages.find((m) => m.role === "ASSISTANT")!;
      for (const answered of session!.messages.filter((m) => m.role === "USER")) {
        expect(new Date(reply.authoredAt).getTime()).toBeGreaterThan(new Date(answered.authoredAt).getTime());
      }

      expect(new Date(session!.openedAt).getTime()).toBeLessThan(new Date(messages[0]!.authoredAt).getTime());
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("listing sessions", () => {
  it("lists the Sessions the user said something in, newest first, named after the first words of the first message", () => {
    const store = createStore();
    const send = (text: string, authoredAt: string) =>
      postMessages(store, {
        sessionId: undefined,
        clientGroupRef: undefined,
        messages: [{ role: "USER", messageId: crypto.randomUUID(), authoredAt, text, braindump: undefined }],
      });
    const older = send("Help me choose a new bike for commuting", "2026-09-23T10:00:00Z");
    const newer = send("Plan the garden", "2026-09-24T10:00:00Z");
    openSession(store, false);
    openSession(store, true);
    closeSession(store, older.status === 200 ? older.body.sessionId : "");

    const listed = listSessions(store);

    expect(listed.map(({ title, closedAt }) => ({ title, closed: closedAt !== undefined }))).toEqual([
      { title: "Plan the garden", closed: false },
      { title: "Help me choose a new", closed: true },
    ]);
    expect(listed[0]?.sessionId).toBe(newer.status === 200 ? newer.body.sessionId : "");
    expect(getSession(store, listed[0]!.sessionId).body).toMatchObject({ title: "Plan the garden" });
  });
});

describe("approvals", () => {
  const template = { connector: "Mailbox", tool: "search_messages", kind: "LOOKUP" as const, arguments: "{}", offered: ["ONCE" as const, "DENY" as const] };

  it("records the first answer and returns it on a second", () => {
    vi.useFakeTimers();
    try {
      const store = createStore();
      const sent = postMessages(store, {
        sessionId: undefined,
        clientGroupRef: undefined,
        messages: [{ role: "USER", messageId: "m1", authoredAt: "2026-09-23T10:00:00Z", text: "hi", braindump: undefined }],
      });
      store.nextApproval = template;
      vi.advanceTimersByTime(REPLY_DELAY_MS);
      expect(sent.status).toBe(200);
      const [request] = pendingApprovals(store);

      expect(answerApproval(store, request!.approvalId, { choice: "ALWAYS", reason: undefined }).status).toBe(400);
      expect(answerApproval(store, request!.approvalId, { choice: "DENY", reason: "no" })).toMatchObject({ status: 200, body: { status: "DENIED", reason: "no" } });
      expect(answerApproval(store, request!.approvalId, { choice: "ONCE", reason: undefined })).toMatchObject({ status: 409, body: { status: "DENIED" } });
      expect(pendingApprovals(store)).toEqual([]);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("switching the model", () => {
  it("switches to a served model and refuses one it does not serve", () => {
    const store = createStore();

    expect(switchModel(store, { name: "gemma-4-26b-a4b-it-4bit" })).toEqual({
      status: 200,
      body: { current: "gemma-4-26b-a4b-it-4bit", available: store.models.available },
    });
    expect(switchModel(store, { name: "nope" })).toEqual({ status: 400, body: { code: "model-not-served", description: undefined } });
    expect(store.models.current).toBe("gemma-4-26b-a4b-it-4bit");
  });
});

describe("the telemetry of a turn", () => {
  it("starts and stops each step once, the model call lasting until the reply, the steps of the turn under it", () => {
    const steps = turnSteps("s1", REPLY_DELAY_MS, 10);
    const turn = steps.find(({ event }) => event.name === "turn")!.event;
    const reply = steps.filter(({ event }) => event.name === "model.reply");

    for (const id of new Set(steps.map(({ event }) => event.id))) {
      expect(steps.filter(({ event }) => event.id === id).map(({ event }) => event.kind)).toEqual(["start", "stop"]);
    }
    expect(reply[1]!.atMs).toBeLessThan(REPLY_DELAY_MS);
    expect(reply[0]!.event.parent).toBe(turn.id);
    expect(steps.every(({ event }) => event.keys.session === "s1")).toBe(true);
  });
});
