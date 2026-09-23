import { describe, expect, it, vi } from "vitest";
import { REPLY_DELAY_MS, createStore, getSession, postMessages } from "./fake-backend";

/**
 * The seed of the real server's test suite (build-decisions.md §6): the
 * same messageId posted twice stores once and returns the same sessionId.
 */
describe("postMessages idempotency", () => {
  it("stores a repeated messageId once and returns the same sessionId", () => {
    const store = createStore();
    const message = { role: "USER" as const, messageId: "m1", authoredAt: "2026-09-23T10:00:00Z", text: "hi" };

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

describe("replies", () => {
  it("answers a message once, even when a lost ack makes the client post it again", () => {
    vi.useFakeTimers();
    try {
      const store = createStore();
      const message = { role: "USER" as const, messageId: "m1", authoredAt: "2026-09-23T10:00:00Z", text: "hi" };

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
        { role: "USER" as const, messageId: "m1", authoredAt: "2026-09-23T10:00:00Z", text: "a" },
        { role: "USER" as const, messageId: "m2", authoredAt: "2026-09-23T10:00:01Z", text: "b" },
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
